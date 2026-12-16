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
 */
export function createProfileSaver(deps: {
  current: () => ProfileDto | null;
  put: (next: ProfileDto) => Promise<ProfileResponse>;
  accept: (res: ProfileResponse) => void;
}): (patch: ProfilePatch) => Promise<void> {
  let tail: Promise<unknown> = Promise.resolve();
  return (patch) => {
    const run = async () => {
      const cur = deps.current();
      if (!cur) return;
      deps.accept(await deps.put(applyProfilePatch(cur, patch)));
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
