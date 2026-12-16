import { ApiError, api } from '../api';
import { heroApi } from '../api/hero';
import {
  HEARTH_XP,
  NOTE_MAX_CHARS,
  addPending,
  bossForWeek,
  claimHearthOp,
  hearthOffered,
  hearthToast,
  loadUnlessDropped,
  normalizeNote,
  overlayRecap,
  pendingAfterSync,
  refusedRecapChanges,
  restoreArt,
  restorePending,
  withHearth,
  withoutRefused,
} from '../hero';
import { applyLocalReward } from '../localRpg';
import { getKvCache, getSyncRejected, saveKvCache } from '../offline';
import { salo } from '../state.svelte';
import type { PixelShopItem } from '../types';
import type { BossStatusDto, PendingRecap, PixelGrid, RecapDto } from '../types/hero';
import { todayIsoDate } from '../units';

const BOSS_FLASH_MS = 380;
// Device keys (kv_cache). Sign-out and an account switch wipe all of kv_cache, and `reset`
// clears memory, so they need no user in the name (see `reset`).
/** Where `pending` is kept on the device, so a reload before sync cannot forget it. */
const PENDING_KEY = 'hero_pending';
const BOSS_KEY = 'hero_boss';
const recapKey = (date: string) => `hero_recap:${date}`;
/** The newest refusal (`sync_rejected`) already taken off `pending`. */
const REFUSALS_SEEN_KEY = 'hero_refusals_seen';
const SHOP_OFFLINE_MSG = 'Shop purchases need a server connection';

function prefersReducedMotion(): boolean {
  return (
    typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches
  );
}

class HeroStore {
  boss = $state<BossStatusDto | null>(null);
  recaps = $state<Record<string, RecapDto>>({});
  /**
   * Local recap changes still in the sync queue; they win over server reads. Saved on the device
   * on every change (`setPending`) and restored by `init`.
   */
  pending = $state<Record<string, PendingRecap>>({});
  /** True once `init` has restored `pending`. Until then a hearth claim is refused. */
  ready = $state(false);
  /** True once the first boss load has settled, so the card can tell loading from offline. */
  bossSettled = $state(false);
  /** True for 380ms after the boss takes damage (never under reduced motion). */
  bossFlash = $state(false);
  private flashTimer: ReturnType<typeof setTimeout> | null = null;
  private restoring: Promise<void> | null = null;
  /** Counts drops of queued recap changes; a recap read out across one is stale (I2). */
  private drops = 0;

  constructor() {
    // Sign-out or another account: forget this user's hero data (see `reset`).
    salo.onUserReset(() => this.reset());
  }

  /**
   * Forgets the signed-in user's hero data. The session has already ended, so every load still
   * on its way writes nothing (each checks `salo.captureSession`). Memory is cleared here and the
   * device keys go with the wholesale kv_cache wipe that follows. `pending` may go with them:
   * sign-out drops this user's queued ops (or has synced them), and after an account switch the
   * old user's ops can only flush through an online sign-in, which syncs them before the server
   * copy is read. `ready` and `restoring` are cleared so the next user's `init` restores afresh.
   */
  reset(): void {
    if (this.flashTimer) clearTimeout(this.flashTimer);
    this.flashTimer = null;
    this.boss = null;
    this.bossSettled = false;
    this.bossFlash = false;
    this.recaps = {};
    this.pending = {};
    this.ready = false;
    this.restoring = null;
  }

  /**
   * Restores the queued recap changes saved on this device. Without it, an offline hearth claim
   * on a day whose recap was never loaded would be forgotten by a reload before sync and offered
   * (and applied) again. Runs once; later calls return the same promise.
   */
  init(): Promise<void> {
    this.restoring ??= (async () => {
      const live = salo.captureSession();
      let saved: unknown;
      try {
        saved = await getKvCache<unknown>(PENDING_KEY);
      } catch {
        // No device storage: keep what is in memory.
      }
      if (!live()) return;
      const hadChanges = Object.keys(this.pending).length > 0;
      this.pending = restorePending(saved, this.pending);
      this.ready = true;
      // Changes made before the restore were held back from the device (see `setPending`).
      if (hadChanges) void saveKvCache(PENDING_KEY, this.pending);
    })();
    return this.restoring;
  }

  private setPending(next: Record<string, PendingRecap>) {
    this.pending = next;
    // Until `init` has read the saved copy, writing would overwrite it; `init` saves the merge.
    if (this.ready) void saveKvCache(PENDING_KEY, next);
  }

  /**
   * This week's boss: the device copy first (so the card paints at once), then the server's.
   * Offline the device copy stays, unless it is from another week.
   */
  async loadBoss(): Promise<void> {
    const live = salo.captureSession();
    const today = todayIsoDate();
    try {
      if (!this.boss) {
        const cached = bossForWeek(await getKvCache<BossStatusDto>(BOSS_KEY).catch(() => undefined), today);
        if (!live()) return;
        if (cached && !this.boss) this.boss = cached;
      }
      let next: BossStatusDto | null;
      try {
        next = await heroApi.getBoss(today);
        if (!live()) return;
        void saveKvCache(BOSS_KEY, next);
      } catch {
        next = bossForWeek(await getKvCache<BossStatusDto>(BOSS_KEY), today);
        if (!live()) return;
        if (!next) {
          // Offline in a new week: last week's boss would show the wrong fight.
          this.boss = bossForWeek(this.boss, today);
          return;
        }
      }
      this.showBoss(next);
    } finally {
      if (live()) this.bossSettled = true;
    }
  }

  private showBoss(next: BossStatusDto) {
    const prev = this.boss;
    this.boss = next;
    if (
      prev &&
      prev.week_start === next.week_start &&
      next.damage > prev.damage &&
      !prefersReducedMotion()
    ) {
      this.flashBoss();
    }
  }

  /**
   * The recap for `date`, with the queued changes laid over it. A server read that was out while
   * queued changes were dropped is read again (`loadUnlessDropped`), so it cannot un-claim the
   * hearth. Offline, the device copy.
   */
  async loadRecap(date: string): Promise<void> {
    const live = salo.captureSession();
    let server: RecapDto | undefined;
    try {
      server = await loadUnlessDropped(() => heroApi.getRecap(date, todayIsoDate()), () => this.drops);
      if (!server) return;
    } catch {
      server = await getKvCache<RecapDto>(recapKey(date));
    }
    if (!server || !live()) return;
    const merged = overlayRecap(server, this.pending[date]);
    this.recaps[date] = merged;
    void saveKvCache(recapKey(date), merged);
  }

  /** Returns false (with a toast) when the note is over the limit. */
  saveNote(date: string, raw: string): boolean {
    const { note, tooLong } = normalizeNote(raw);
    if (tooLong) {
      salo.toast(`Notes can be at most ${NOTE_MAX_CHARS} characters`);
      return false;
    }
    this.setPending(addPending(this.pending, date, { note }));
    const cur = this.recaps[date];
    if (cur) {
      this.recaps[date] = { ...cur, note };
      void saveKvCache(recapKey(date), this.recaps[date]);
    }
    void salo.commitMutation('save_recap_note', { date, note });
    salo.toast('Note saved');
    return true;
  }

  claimHearth(date: string): void {
    const hero = salo.heroProfile;
    if (!hero) return;
    const today = todayIsoDate();
    // Before `init` the device's queued claims are unknown, so nothing may be claimed yet.
    if (!this.ready || !hearthOffered(date, today, this.recaps[date], this.pending[date])) return;

    this.setPending(addPending(this.pending, date, { hearth: true }));
    const cur = this.recaps[date];
    if (cur) {
      this.recaps[date] = {
        ...cur,
        hearth_claimed: true,
        xp_earned: cur.xp_earned + HEARTH_XP,
      };
      void saveKvCache(recapKey(date), this.recaps[date]);
    }

    const delta = withHearth(applyLocalReward(hero, HEARTH_XP, 0), hero.hp);
    salo.heroProfile = {
      ...hero,
      level: delta.level,
      xp: delta.xp,
      xp_to_next: delta.xp_to_next,
      coins: delta.coins,
      hp: delta.hp,
      max_hp: delta.max_hp,
    };
    void salo.persistQuestsSnapshotLocal();
    void salo.commitMutation('claim_hearth', claimHearthOp(date, today));
    salo.toast(hearthToast(delta));
  }

  saveTapestry(grid: PixelGrid | null): void {
    if (!salo.heroProfile) return;
    salo.heroProfile = {
      ...salo.heroProfile,
      tapestry: grid,
      updated_at: new Date().toISOString(),
    };
    void salo.persistQuestsSnapshotLocal();
    void salo.commitMutation('update_tapestry', { grid });
    salo.toast('Tapestry saved');
  }

  /**
   * Clears the saved hero art so the composed look shows. This is the only way the art is
   * cleared; the toast's Undo puts back exactly the grid that was saved (offline-first, like the
   * clear itself).
   */
  useComposedHero(): void {
    const art = salo.heroProfile?.custom_pixel_grid;
    if (!art) return;
    const restore = restoreArt(art);
    salo.updateHeroAvatarLocal({ custom_pixel_grid: null });
    salo.toast('Composed hero showing', {
      undo: () => salo.updateHeroAvatarLocal(restoreArt(restore.custom_pixel_grid)),
    });
  }

  /** The shop is online-only: the coin balance is server-authoritative. */
  async buyItem(item: PixelShopItem): Promise<void> {
    if (!salo.online) {
      salo.toast(SHOP_OFFLINE_MSG);
      return;
    }
    const live = salo.captureSession();
    try {
      const updated = await api.buyShopItem(item.id, true);
      if (!live()) return;
      salo.heroProfile = updated;
      void salo.persistQuestsSnapshotLocal();
      salo.toast(`Unlocked ${item.name}`);
    } catch (e) {
      if (!live()) return;
      salo.toast(e instanceof ApiError ? e.message : SHOP_OFFLINE_MSG);
      // Already unlocked (409), or the answer was lost after the request went out: the server
      // may have the purchase, so take its gold and unlocks.
      if (!(e instanceof ApiError) || e.status === 409) void salo.loadHero();
    }
  }

  /**
   * Once the sync queue is empty the server has every local change, so the overlay can go,
   * except for dates with no recap loaded, where it is the only record (see `pendingAfterSync`).
   * Changes the server refused then leave the overlay too (`dropRefused`).
   */
  dropPendingIfSynced(): void {
    if (!this.ready || salo.queuedCount !== 0) return;
    const next = pendingAfterSync(this.pending, this.recaps);
    if (Object.keys(next).length !== Object.keys(this.pending).length) {
      this.drops += 1;
      this.setPending(next);
    }
    void this.dropRefused().catch(() => {});
  }

  /**
   * A `save_recap_note` or `claim_hearth` the server refused (the `sync_rejected` record) is
   * taken off `pending`, and its date's recap is read again, so the screen shows the server's
   * note and hearth. Each refusal is handled once: the newest one handled is kept on the device.
   * The store's own reload after a refusal brings back the hero's XP and HP.
   */
  private async dropRefused(): Promise<void> {
    const live = salo.captureSession();
    const [seen, rejected] = await Promise.all([
      getKvCache<string>(REFUSALS_SEEN_KEY),
      getSyncRejected(salo.user?.id ?? null),
    ]);
    if (!live() || !this.ready) return;
    const { changes, latest } = refusedRecapChanges(rejected, typeof seen === 'string' ? seen : null);
    if (latest && latest !== seen) void saveKvCache(REFUSALS_SEEN_KEY, latest);
    const dates = Object.keys(changes);
    if (dates.length === 0) return;
    const next = withoutRefused(this.pending, changes);
    if (next !== this.pending) {
      this.drops += 1;
      this.setPending(next);
    }
    // The loaded copy (memory and device) still shows the refused change: read the server's.
    for (const date of dates) this.loadRecap(date).catch(() => {});
  }

  private flashBoss() {
    if (this.flashTimer) clearTimeout(this.flashTimer);
    this.bossFlash = true;
    this.flashTimer = setTimeout(() => {
      this.bossFlash = false;
      this.flashTimer = null;
    }, BOSS_FLASH_MS);
  }
}

export const heroStore = new HeroStore();
