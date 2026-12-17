import { ApiError } from '../../lib/api';
import type { ProfilePatch } from '../../lib/profileSaver';
import { salo } from '../../lib/state.svelte';
import type { ProfileDto } from '../../lib/types';

/**
 * Profile changes go to the server as before; the diary picks up the new targets. A change
 * that depends on the profile passes a function, so it reads the profile when its save runs.
 */
export async function save(patch: ProfilePatch, offlineMsg = 'Updating your targets requires server connection') {
  try {
    await salo.saveProfile(patch);
    void salo.loadDiary(salo.activeDate);
    return true;
  } catch (err) {
    salo.toast(err instanceof ApiError ? err.message : offlineMsg);
    return false;
  }
}

/** A biometric number: checked against its range, then saved; a bad entry snaps back. */
export async function setNumber(
  el: HTMLInputElement,
  shown: () => number,
  min: number,
  max: number,
  toPatch: (v: number) => Partial<ProfileDto>,
  rangeMsg: string,
) {
  const restore = () => (el.value = String(shown()));
  const raw = el.value.trim();
  if (raw === '') return restore();
  const v = Number(raw);
  if (!Number.isFinite(v) || v < min || v > max) {
    salo.toast(rangeMsg);
    return restore();
  }
  if (v === shown()) return;
  if (!(await save(toPatch(v)))) restore();
}

/** A select: saved, or put back to the stored value when the save fails. */
export function setSelect(el: HTMLSelectElement, stored: (p: ProfileDto) => string, patch: ProfilePatch) {
  void save(patch).then((ok) => {
    if (!ok && salo.profile) el.value = stored(salo.profile);
  });
}
