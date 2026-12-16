// Pure: profile saves one at a time, each applied to the profile as it is when its turn comes.
// Type-only imports, so `node --test` loads it directly.

import type { CustomMacroTargets, NutritionTargets, ProfileDto, ProfileResponse } from './types';

/**
 * Fields to change, or a function that reads the profile as it is when the save runs. Use the
 * function form whenever the change depends on the profile (a toggle, one custom macro), so a
 * save still queued behind another builds on that one's result instead of on a stale copy.
 */
export type ProfilePatch = Partial<ProfileDto> | ((current: ProfileDto) => Partial<ProfileDto>);

export function applyProfilePatch(current: ProfileDto, patch: ProfilePatch): ProfileDto {
  return { ...current, ...(typeof patch === 'function' ? patch(current) : patch) };
}

/**
 * Returns `save(patch)`. Saves run in order; each one sends the latest profile with its patch
 * applied and hands the server's answer to `accept`. A failed save rejects its own promise and
 * does not stop the ones after it.
 *
 * With `session`, each save belongs to the session it was asked in. Once that session ends
 * (sign-out, another account), the save sends nothing more, drops the server's answer and does
 * not fail, so nothing written for the old account lands and no caller restores a field from a
 * profile that is gone.
 */
export function createProfileSaver(deps: {
  current: () => ProfileDto | null;
  put: (next: ProfileDto) => Promise<ProfileResponse>;
  accept: (res: ProfileResponse) => void;
  /** Called when a save is asked for; the check it returns is true while that session lasts. */
  session?: () => () => boolean;
}): (patch: ProfilePatch) => Promise<void> {
  let tail: Promise<unknown> = Promise.resolve();
  return (patch) => {
    const live = deps.session?.() ?? (() => true);
    const run = async () => {
      if (!live()) return;
      const cur = deps.current();
      if (!cur) return;
      let res: ProfileResponse;
      try {
        res = await deps.put(applyProfilePatch(cur, patch));
      } catch (err) {
        if (live()) throw err;
        return;
      }
      if (live()) deps.accept(res);
    };
    const next = tail.then(run);
    tail = next.catch(() => {});
    return next;
  };
}

/** The profile's custom macros, or the targets' grams when it has none yet (no calorie target). */
export function customMacrosOf(p: ProfileDto, targets: NutritionTargets | null): CustomMacroTargets {
  return (
    p.custom_macros ?? {
      protein_g: targets?.protein_g ?? 0,
      carbs_g: targets?.carbs_g ?? 0,
      fat_g: targets?.fat_g ?? 0,
      kcal: null,
    }
  );
}
