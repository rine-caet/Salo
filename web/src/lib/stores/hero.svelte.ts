import { ApiError, api } from '../api';
import { heroApi } from '../api/hero';
import {
  HEARTH_XP,
  NOTE_MAX_CHARS,
  addPending,
  claimHearthOp,
  hearthOffered,
  hearthToast,
  normalizeNote,
  overlayRecap,
  pendingAfterSync,
  restoreArt,
  restorePending,
  withHearth,
} from '../hero';
import { applyLocalReward } from '../localRpg';
import { getKvCache, saveKvCache } from '../offline';
import { salo } from '../state.svelte';
import type { PixelShopItem } from '../types';
import type { BossStatusDto, PendingRecap, PixelGrid, RecapDto } from '../types/hero';
import { todayIsoDate } from '../units';

const BOSS_FLASH_MS = 380;
/** Where `pending` is kept on the device, so a reload before sync cannot forget it. */
const PENDING_KEY = 'hero_pending';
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
  /** True for 380ms after the boss takes damage (never under reduced motion). */
  bossFlash = $state(false);
  private flashTimer: ReturnType<typeof setTimeout> | null = null;
  private restoring: Promise<void> | null = null;

  /**
   * Restores the queued recap changes saved on this device. Without it, an offline hearth claim
   * on a day whose recap was never loaded would be forgotten by a reload before sync and offered
   * (and applied) again. Runs once; later calls return the same promise.
   */
  init(): Promise<void> {
    this.restoring ??= (async () => {
      let saved: unknown;
      try {
        saved = await getKvCache<unknown>(PENDING_KEY);
      } catch {
        // No device storage: keep what is in memory.
      }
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

  async loadBoss(): Promise<void> {
    let next: BossStatusDto | undefined;
    try {
      next = await heroApi.getBoss(todayIsoDate());
      void saveKvCache('hero_boss', next);
    } catch {
      next = await getKvCache<BossStatusDto>('hero_boss');
    }
    if (!next) return;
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

  async loadRecap(date: string): Promise<void> {
    let server: RecapDto | undefined;
    try {
      server = await heroApi.getRecap(date, todayIsoDate());
    } catch {
      server = await getKvCache<RecapDto>(`hero_recap:${date}`);
    }
    if (!server) return;
    const merged = overlayRecap(server, this.pending[date]);
    this.recaps[date] = merged;
    void saveKvCache(`hero_recap:${date}`, merged);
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
      void saveKvCache(`hero_recap:${date}`, this.recaps[date]);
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
      void saveKvCache(`hero_recap:${date}`, this.recaps[date]);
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
    try {
      const updated = await api.buyShopItem(item.id, true);
      salo.heroProfile = updated;
      void salo.persistQuestsSnapshotLocal();
      salo.toast(`Unlocked ${item.name}`);
    } catch (e) {
      salo.toast(e instanceof ApiError ? e.message : SHOP_OFFLINE_MSG);
    }
  }

  /**
   * Once the sync queue is empty the server has every local change, so the overlay can go,
   * except for dates with no recap loaded, where it is the only record (see `pendingAfterSync`).
   */
  dropPendingIfSynced(): void {
    if (!this.ready || salo.queuedCount !== 0) return;
    const next = pendingAfterSync(this.pending, this.recaps);
    if (Object.keys(next).length !== Object.keys(this.pending).length) this.setPending(next);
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
