import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  addDaysIso,
  addPending,
  appearancePatch,
  bossForWeek,
  bossPath,
  canClaimHearth,
  claimHearthOp,
  createDefaultTapestry,
  createEmptyTapestry,
  DEFAULT_HERO_NAME,
  draftFromHero,
  formatKcal,
  formatXpEarned,
  hearthOffered,
  hearthToast,
  isHearthClaimed,
  loadUnlessDropped,
  mergeDraft,
  overlayRecap,
  pct,
  pendingAfterSync,
  recapGlows,
  recapPath,
  refusedRecapChanges,
  restoreArt,
  restorePending,
  rpgToast,
  syncStudio,
  weekStartIso,
  withHearth,
  withoutRefused,
  workoutLabel,
} from './hero.ts';
import type { RejectedOp } from './outbox.ts';
import type { BossStatusDto, HeroDraft, PendingRecap, RecapDto } from './types/hero.ts';
import type { RpgDeltaResult } from './types.ts';

function recap(over: Partial<RecapDto> = {}): RecapDto {
  return {
    date: '2026-12-14',
    kcal: 1800,
    target_kcal: 2100,
    workout_status: 'done',
    water_ml: 0,
    water_goal_ml: 2000,
    quests_completed: 3,
    boss_damage: 12,
    xp_earned: 30,
    note: null,
    hearth_claimed: false,
    ...over,
  };
}

function rpg(over: Partial<RpgDeltaResult> = {}): RpgDeltaResult {
  return {
    level: 3,
    xp: 40,
    xp_to_next: 200,
    coins: 100,
    hp: 48,
    max_hp: 50,
    xp_delta: 20,
    coins_delta: 0,
    hp_delta: 0,
    leveled_up: false,
    levels_gained: 0,
    ...over,
  };
}

test('paths_always_carry_today', () => {
  assert.equal(bossPath('2026-12-14'), '/api/v1/hero/boss?date=2026-12-14');
  assert.equal(
    recapPath('2026-12-13', '2026-12-14'),
    '/api/v1/hero/recap/2026-12-13?today=2026-12-14',
  );
  assert.deepEqual(claimHearthOp('2026-12-14', '2026-12-14'), {
    date: '2026-12-14',
    today: '2026-12-14',
  });
});

test('hearth_claimable_window', () => {
  assert.equal(canClaimHearth('2026-12-16', '2026-12-16', false), true);
  assert.equal(canClaimHearth('2026-12-15', '2026-12-16', false), true);
  assert.equal(canClaimHearth('2026-12-14', '2026-12-16', false), false);
  assert.equal(canClaimHearth('2026-12-17', '2026-12-16', false), false);
  assert.equal(canClaimHearth('2026-12-16', '2026-12-16', true), false);
  assert.equal(addDaysIso('2026-01-01', -1), '2025-12-31');
  assert.equal(addDaysIso('2024-03-01', -1), '2024-02-29');
});

test('hearth_delta_caps_hp_and_levels', () => {
  const capped = withHearth(rpg({ hp: 48, max_hp: 50, leveled_up: false }), 48);
  assert.equal(capped.hp, 50);
  assert.equal(capped.hp_delta, 2);

  const low = withHearth(rpg({ hp: 10, max_hp: 50, leveled_up: false }), 10);
  assert.equal(low.hp, 14);
  assert.equal(low.hp_delta, 4);

  const levelled = withHearth(rpg({ hp: 50, max_hp: 50, leveled_up: true, hp_delta: 7 }), 43);
  assert.equal(levelled.hp, 50);
  assert.equal(levelled.hp_delta, 7);
  assert.equal(levelled.leveled_up, true);
});

test('overlay_keeps_pending_note_and_hearth', () => {
  const server = recap({ note: 'old', hearth_claimed: false, xp_earned: 30 });
  const both = overlayRecap(server, { note: 'new', hearth: true });
  assert.equal(both.note, 'new');
  assert.equal(both.hearth_claimed, true);
  assert.equal(both.xp_earned, 50);

  const already = overlayRecap(recap({ hearth_claimed: true, xp_earned: 50 }), { hearth: true });
  assert.equal(already.hearth_claimed, true);
  assert.equal(already.xp_earned, 50);

  const cleared = overlayRecap(recap({ note: 'old' }), { note: null });
  assert.equal(cleared.note, null);

  const untouched = overlayRecap(server, undefined);
  assert.deepEqual(untouched, server);

  const hearthOnly = overlayRecap(recap({ note: 'keep' }), { hearth: true });
  assert.equal(hearthOnly.note, 'keep');
});

test('workout_labels', () => {
  assert.deepEqual(workoutLabel('done'), { label: 'Done', tone: 'sage' });
  assert.deepEqual(workoutLabel('in_progress'), { label: 'In progress', tone: 'teal' });
  assert.deepEqual(workoutLabel('scheduled'), { label: 'Scheduled', tone: 'teal' });
  assert.deepEqual(workoutLabel('rest'), { label: 'Rest day', tone: 'muted' });
  assert.deepEqual(workoutLabel('missed'), { label: 'Missed', tone: 'terra' });
  assert.deepEqual(workoutLabel('none'), { label: 'No plan', tone: 'muted' });
  assert.deepEqual(workoutLabel('something_new'), { label: 'No plan', tone: 'muted' });
});

test('pct_and_glow', () => {
  assert.equal(pct(250, 500), 50);
  assert.equal(pct(600, 500), 100);
  assert.equal(pct(-1, 500), 0);
  assert.equal(pct(5, 0), 0);
  assert.equal(recapGlows(1079), false);
  assert.equal(recapGlows(1080), true);
});

test('tapestry_presets', () => {
  const empty = createEmptyTapestry();
  assert.equal(empty.length, 12);
  for (const row of empty) {
    assert.equal(row.length, 12);
    assert.ok(row.every((c) => c === null));
  }

  const def = createDefaultTapestry();
  assert.equal(def.length, 12);
  for (const row of def) assert.equal(row.length, 12);
  assert.equal(def[1][2], '#5c4033');
  assert.equal(def[5][5], '#f8e3a3');
  assert.equal(def[4][5], '#d99643');
  assert.equal(def[8][3], '#6b8e5b');
  assert.equal(def[0][0], null);
  for (const row of def) {
    for (const cell of row) {
      if (cell !== null) assert.match(cell, /^#[0-9a-f]{6}$/);
    }
  }
});

test('recap_values_format', () => {
  assert.equal(formatKcal(1840.4, 2100), '1,840 / 2,100 kcal');
  assert.equal(formatKcal(0, 0), '0 / 0 kcal');
});

test('hearth_toast_shows_hp_restored', () => {
  const toast = (base: Partial<RpgDeltaResult>, prevHp: number) =>
    hearthToast(withHearth(rpg(base), prevHp));
  assert.equal(toast({ hp: 10, max_hp: 50 }, 10), 'Rested by the hearth · +20 XP · +4 HP');
  assert.equal(toast({ hp: 48, max_hp: 50 }, 48), 'Rested by the hearth · +20 XP · +2 HP');
  assert.equal(toast({ hp: 50, max_hp: 50 }, 50), 'Rested by the hearth · +20 XP');
  assert.equal(toast({ level: 4, leveled_up: true, hp_delta: 7 }, 43), 'Level up! Lv 4');
});

test('pending_kept_for_dates_without_recap', () => {
  const pending = {
    '2026-12-14': { hearth: true },
    '2026-12-15': { note: 'walked' },
    '2026-12-16': { note: null, hearth: true },
  };
  // 12-14 and 12-15 have a recap that already shows the change; 12-16 has only `pending`.
  const recaps = {
    '2026-12-14': recap({ date: '2026-12-14', hearth_claimed: true }),
    '2026-12-15': recap({ date: '2026-12-15', note: 'walked' }),
  };
  assert.deepEqual(pendingAfterSync(pending, recaps), {
    '2026-12-16': { note: null, hearth: true },
  });
  assert.deepEqual(pendingAfterSync({}, recaps), {});
  assert.deepEqual(pendingAfterSync(pending, {}), pending);
});

const SAVED: HeroDraft = {
  hero_name: 'Mira',
  skin_tone: '#f1c27d',
  hair_style: 'bob',
  hair_color: '#1f2937',
  outfit: 'adventurer_tunic',
  hat: null,
  accessory: 'lantern',
  pet: 'tarsier',
};

test('draft_from_hero_fills_old_or_missing_fields', () => {
  // A whole profile goes in; only the look comes out.
  const profile = { ...SAVED, user_id: 'u1', level: 3, coins: 40 };
  assert.deepEqual(draftFromHero(profile), SAVED);
  // A damaged or very old cache: every field still has a usable value, never undefined.
  const old = { hero_name: '', skin_tone: null, hat: undefined } as unknown as HeroDraft;
  const draft = draftFromHero(old);
  assert.equal(draft.hero_name, DEFAULT_HERO_NAME);
  assert.equal(draft.skin_tone, '#f1c27d');
  assert.equal(draft.hair_style, 'spiky');
  assert.equal(draft.hair_color, '#1f2937');
  assert.equal(draft.outfit, 'adventurer_tunic');
  assert.equal(draft.hat, null);
  assert.equal(draft.accessory, null);
  assert.equal(draft.pet, null);
});

test('draft_sync_keeps_unsaved_edits', () => {
  // First sync: the draft is the saved hero.
  assert.deepEqual(mergeDraft(SAVED, null, SAVED), SAVED);

  // The owner changed the hair colour but has not saved; the shop then equips a hat.
  const edited = { ...SAVED, hair_color: '#dc2626' };
  const afterShop = { ...SAVED, hat: 'straw_hat' };
  assert.deepEqual(mergeDraft(edited, SAVED, afterShop), { ...edited, hat: 'straw_hat' });

  // A save that changed nothing in the look (tapestry, hero art) leaves the edit alone.
  assert.deepEqual(mergeDraft(edited, SAVED, { ...SAVED }), edited);

  // A field the saved hero changed wins over the edit to that same field.
  const renamed = { ...SAVED, hero_name: 'Salo Hero' };
  assert.deepEqual(mergeDraft({ ...SAVED, hero_name: '  ' }, SAVED, renamed), renamed);
});

test('hearth_claim_survives_reload', () => {
  const today = '2026-12-17';
  // The device cache: `saveKvCache` stores a JSON clone, and a reload reads it back.
  const kv = new Map<string, string>();
  const persist = (p: Record<string, PendingRecap>) => kv.set('hero_pending', JSON.stringify(p));

  // Offline, the first open of the day: no recap loaded or cached, so only `pending` knows.
  let pending: Record<string, PendingRecap> = {};
  assert.equal(hearthOffered(today, today, undefined, pending[today]), true);
  pending = addPending(pending, today, { hearth: true });
  persist(pending);
  assert.equal(hearthOffered(today, today, undefined, pending[today]), false);

  // The app is killed and reopened before sync: a new store starts empty and restores.
  const restored = restorePending(JSON.parse(kv.get('hero_pending')!), {});
  assert.equal(isHearthClaimed(undefined, restored[today]), true);
  assert.equal(hearthOffered(today, today, undefined, restored[today]), false);

  // A note saved after the claim keeps the claim.
  const both = addPending(restored, today, { note: 'walked' });
  assert.deepEqual(both[today], { hearth: true, note: 'walked' });
});

test('restore_pending_checks_and_merges', () => {
  assert.deepEqual(restorePending(undefined), {});
  assert.deepEqual(restorePending('x'), {});
  assert.deepEqual(restorePending([{ hearth: true }]), {});
  assert.deepEqual(
    restorePending({
      '2026-12-16': { hearth: true, note: 'a' },
      '2026-12-15': { note: null },
      'not-a-date': { hearth: true },
      '2026-12-14': { hearth: 'yes', note: 4 },
      '2026-12-13': null,
    }),
    { '2026-12-16': { hearth: true, note: 'a' }, '2026-12-15': { note: null } },
  );
  // Changes made since start-up are newer than the saved copy: they win field by field.
  assert.deepEqual(
    restorePending(
      { '2026-12-16': { hearth: true, note: 'old' } },
      { '2026-12-16': { note: 'new' }, '2026-12-17': { note: null } },
    ),
    { '2026-12-16': { hearth: true, note: 'new' }, '2026-12-17': { note: null } },
  );
});

// A 2x2 stand-in for a sprite: the sync rules do not depend on the size.
const g = (c: string | null) => [[c, null], [null, c]];

test('studio_painter_follows_the_saved_hero_until_drawn', () => {
  const tap = g('#5c4033');
  const withHat = { ...SAVED, hat: 'salakot' };

  // First sync with no art: the painter shows the composed hero, clean.
  let s = syncStudio(null, { look: SAVED, art: null, composed: g('#aaaaaa'), tapestry: tap });
  assert.deepEqual(s.draft, SAVED);
  assert.deepEqual(s.painter, g('#aaaaaa'));
  assert.equal(s.painterDirty, false);

  // A saved look change (Save appearance, a shop equip or buy) while clean: the painter follows,
  // so "Save hero art" can never store the old sprite.
  s = syncStudio(s, { look: withHat, art: null, composed: g('#bbbbbb'), tapestry: tap });
  assert.deepEqual(s.painter, g('#bbbbbb'));
  assert.equal(s.draft.hat, 'salakot');

  // The owner draws: their drawing stays through a later look change.
  s = { ...s, painter: g('#ff0000'), painterDirty: true };
  s = syncStudio(s, { look: SAVED, art: null, composed: g('#aaaaaa'), tapestry: tap });
  assert.deepEqual(s.painter, g('#ff0000'));
  assert.equal(s.painterDirty, true);

  // The drawing is saved as art: it is clean again and stays on the canvas.
  s = syncStudio(s, { look: SAVED, art: g('#ff0000'), composed: g('#aaaaaa'), tapestry: tap });
  assert.deepEqual(s.painter, g('#ff0000'));
  assert.equal(s.painterDirty, false);

  // Art saved on another device while clean: the painter shows it.
  s = syncStudio(s, { look: SAVED, art: g('#00ff00'), composed: g('#aaaaaa'), tapestry: tap });
  assert.deepEqual(s.painter, g('#00ff00'));

  // "Use composed hero" while clean: the composed hero shows again.
  s = syncStudio(s, { look: SAVED, art: null, composed: g('#aaaaaa'), tapestry: tap });
  assert.deepEqual(s.painter, g('#aaaaaa'));

  // Saved art at the first sync is what the painter opens with.
  const fresh = syncStudio(null, { look: SAVED, art: g('#123456'), composed: g('#aaaaaa'), tapestry: tap });
  assert.deepEqual(fresh.painter, g('#123456'));
});

test('studio_tapestry_follows_saves_until_drawn', () => {
  const base = { look: SAVED, art: null, composed: g('#aaaaaa') };
  let s = syncStudio(null, { ...base, tapestry: g('#5c4033') });
  assert.deepEqual(s.tapestry, g('#5c4033'));
  assert.equal(s.tapestryDirty, false);

  // Saved elsewhere while clean: follow it.
  s = syncStudio(s, { ...base, tapestry: g('#d99643') });
  assert.deepEqual(s.tapestry, g('#d99643'));

  // Unsaved strokes are kept when another save lands, and the look still merges.
  s = { ...s, tapestry: g('#6b8e5b'), tapestryDirty: true, draft: { ...s.draft, pet: null } };
  s = syncStudio(s, { ...base, look: { ...SAVED, hat: 'salakot' }, tapestry: g('#c45d4b') });
  assert.deepEqual(s.tapestry, g('#6b8e5b'));
  assert.equal(s.tapestryDirty, true);
  assert.equal(s.draft.pet, null);
  assert.equal(s.draft.hat, 'salakot');

  // Once the strokes are what is saved, the draft is clean again.
  s = syncStudio(s, { ...base, tapestry: g('#6b8e5b') });
  assert.equal(s.tapestryDirty, false);
});

test('restore_art_is_an_exact_copy', () => {
  // Exactly what was saved, odd cells included, and not shared with the profile.
  const art = [['#aabbcc', null], ['#112233']];
  const patch = restoreArt(art);
  assert.deepEqual(patch, { custom_pixel_grid: [['#aabbcc', null], ['#112233']] });
  // Not shared: a later edit on either side cannot reach the other.
  patch.custom_pixel_grid[0][0] = '#000000';
  art[1][0] = '#ffffff';
  assert.equal(art[0][0], '#aabbcc');
  assert.equal(patch.custom_pixel_grid[1][0], '#112233');
});

// --- Final fix wave ---------------------------------------------------------------------------

test('a_recap_read_out_while_the_queue_emptied_cannot_unclaim_the_hearth', async () => {
  const date = '2026-12-14';
  // The sheet is open: today's recap is loaded and a read of it is on its way.
  let recaps: Record<string, RecapDto> = { [date]: recap({ hearth_claimed: false, xp_earned: 50 }) };
  let pending: Record<string, PendingRecap> = {};
  let drops = 0;
  // The server answers each read with what it has when the read arrives.
  let serverClaimed = false;
  const reads: boolean[] = [];
  let resolveFirst!: () => void;
  const firstArrives = new Promise<void>((r) => (resolveFirst = r));
  const fetch = async () => {
    const claimed = serverClaimed;
    reads.push(claimed);
    if (reads.length === 1) await firstArrives;
    return recap({ hearth_claimed: claimed, xp_earned: claimed ? 70 : 50 });
  };
  const load = loadUnlessDropped(fetch, () => drops);

  // The owner rests by the hearth; the claim syncs; the queue empties and the overlay goes.
  pending = addPending(pending, date, { hearth: true });
  recaps = { ...recaps, [date]: overlayRecap(recaps[date], pending[date]) };
  serverClaimed = true;
  const next = pendingAfterSync(pending, recaps);
  if (Object.keys(next).length !== Object.keys(pending).length) drops += 1;
  pending = next;

  // The first read, sent before the claim, lands now: it is dropped and read again.
  resolveFirst();
  const copy = await load;
  assert.deepEqual(reads, [false, true]);
  assert.ok(copy);
  recaps = { ...recaps, [date]: overlayRecap(copy, pending[date]) };
  assert.equal(recaps[date].hearth_claimed, true);
  assert.equal(hearthOffered(date, date, recaps[date], pending[date]), false);
});

test('a_recap_read_is_used_when_nothing_was_dropped_and_given_up_after_two_stale_reads', async () => {
  let drops = 0;
  let calls = 0;
  assert.equal(await loadUnlessDropped(async () => ++calls, () => drops), 1);
  assert.equal(calls, 1);

  calls = 0;
  const always = await loadUnlessDropped(async () => {
    calls += 1;
    drops += 1;
    return calls;
  }, () => drops);
  assert.equal(always, undefined);
  assert.equal(calls, 2);

  await assert.rejects(
    loadUnlessDropped(async () => {
      throw new Error('offline');
    }, () => drops),
    /offline/,
  );
});

test('the_week_starts_on_monday', () => {
  assert.equal(weekStartIso('2026-12-14'), '2026-12-14'); // Monday
  assert.equal(weekStartIso('2026-12-17'), '2026-12-14'); // Thursday
  assert.equal(weekStartIso('2026-12-20'), '2026-12-14'); // Sunday
  assert.equal(weekStartIso('2026-12-21'), '2026-12-21');
  assert.equal(weekStartIso('2027-01-01'), '2026-12-28'); // across the year
});

test('a_boss_from_another_week_is_not_shown', () => {
  const boss = { week_start: '2026-12-14', name: 'Slime' } as BossStatusDto;
  assert.equal(bossForWeek(boss, '2026-12-20'), boss);
  assert.equal(bossForWeek(boss, '2026-12-21'), null);
  assert.equal(bossForWeek(undefined, '2026-12-20'), null);
  assert.equal(bossForWeek({ name: 'old' } as BossStatusDto, '2026-12-20'), null);
});

function refusal(over: Partial<RejectedOp>): RejectedOp {
  return {
    op: 'claim_hearth',
    payload: { date: '2026-12-14', today: '2026-12-14' },
    error: 'op[0]: bad',
    user_id: 'u1',
    queued_at: '2026-12-14T10:00:00.000Z',
    rejected_at: '2026-12-14T10:00:05.000Z',
    ...over,
  };
}

test('refused_recap_changes_are_read_once_from_the_record', () => {
  const list = [
    refusal({ rejected_at: '2026-12-14T09:00:00.000Z', payload: { date: '2026-12-13' } }),
    refusal({}),
    refusal({ op: 'save_recap_note', payload: { date: '2026-12-14', note: 'x' } }),
    refusal({ op: 'toggle_task', payload: { id: 't', date: '2026-12-14' } }),
    refusal({ op: null, payload: null }),
    refusal({ op: 'save_recap_note', payload: { date: 'not a date' } }),
  ];
  const all = refusedRecapChanges(list, null);
  assert.deepEqual(all.changes, {
    '2026-12-13': { hearth: true },
    '2026-12-14': { hearth: true, note: true },
  });
  assert.equal(all.latest, '2026-12-14T10:00:05.000Z');

  const later = refusedRecapChanges(list, '2026-12-14T09:00:00.000Z');
  assert.deepEqual(later.changes, { '2026-12-14': { hearth: true, note: true } });
  assert.deepEqual(refusedRecapChanges(list, all.latest).changes, {});
  assert.equal(refusedRecapChanges([], 'x').latest, 'x');
});

test('a_refused_change_leaves_the_queued_overlay', () => {
  const pending: Record<string, PendingRecap> = {
    '2026-12-13': { hearth: true },
    '2026-12-14': { hearth: true, note: 'kept' },
    '2026-12-15': { note: 'refused' },
  };
  assert.deepEqual(
    withoutRefused(pending, { '2026-12-13': { hearth: true }, '2026-12-15': { note: true } }),
    { '2026-12-14': { hearth: true, note: 'kept' } },
  );
  assert.deepEqual(withoutRefused(pending, { '2026-12-14': { hearth: true } }), {
    '2026-12-13': { hearth: true },
    '2026-12-14': { note: 'kept' },
    '2026-12-15': { note: 'refused' },
  });
  assert.equal(withoutRefused(pending, {}), pending);
});

test('xp_earned_is_grouped_like_calories', () => {
  assert.equal(formatXpEarned(1230), '+1,230 XP');
  assert.equal(formatXpEarned(20), '+20 XP');
});

test('save_appearance_sends_the_name_only_when_it_changed', () => {
  const draft = draftFromHero({ hero_name: '  Rine  ' } as HeroDraft);
  assert.equal('hero_name' in appearancePatch(draft, 'Rine'), false);
  assert.equal(appearancePatch(draft, 'Old').hero_name, 'Rine');
  assert.equal(appearancePatch({ ...draft, hero_name: '   ' }, 'Rine').hero_name, DEFAULT_HERO_NAME);
  assert.equal('hero_name' in appearancePatch({ ...draft, hero_name: ' ' }, DEFAULT_HERO_NAME), false);
  assert.equal(appearancePatch(draft, 'Rine').outfit, draft.outfit);
});

test('rpg_toast_is_quiet_in_nutrition_only_mode', () => {
  const delta = {
    level: 3, xp: 40, xp_to_next: 100, coins: 30, hp: 50, max_hp: 50,
    xp_delta: 10, coins_delta: 5, hp_delta: 0, leveled_up: false, levels_gained: 0,
  };
  assert.equal(rpgToast(delta, false), '+10 XP · +5 coins');
  assert.equal(rpgToast(delta, true), null);
  assert.equal(rpgToast({ ...delta, leveled_up: true, level: 4 }, false), 'Level up! Lv 4 · +25 bonus coins');
  assert.equal(rpgToast({ ...delta, leveled_up: true }, true), null);
  assert.equal(rpgToast({ ...delta, xp_delta: 0, coins_delta: 0, hp_delta: -5 }, false), '−5 HP');
  assert.equal(rpgToast({ ...delta, xp_delta: 0, coins_delta: 0 }, false), null);
});
