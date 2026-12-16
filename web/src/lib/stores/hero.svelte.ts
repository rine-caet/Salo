import { ApiError, api } from '../api';
import { heroApi } from '../api/hero';
import {
  HEARTH_XP,
  NOTE_MAX_CHARS,
  canClaimHearth,
  claimHearthOp,
  hearthToast,
  normalizeNote,
  overlayRecap,
  pendingAfterSync,
  withHearth,
} from '../hero';
import { applyLocalReward } from '../localRpg';
import { getKvCache, saveKvCache } from '../offline';
import { salo } from '../state.svelte';
import type { PixelShopItem } from '../types';
import type { BossStatusDto, PendingRecap, PixelGrid, RecapDto } from '../types/hero';
import { todayIsoDate } from '../units';

const BOSS_FLASH_MS = 380;
const SHOP_OFFLINE_MSG = 'Shop purchases need a server connection';

function prefersReducedMotion(): boolean {
  return (
    typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches
  );
}

class HeroStore {
  boss = $state<BossStatusDto | null>(null);
  recaps = $state<Record<string, RecapDto>>({});
  /** Local recap changes still in the sync queue; they win over server reads. */
  pending = $state<Record<string, PendingRecap>>({});
  /** True for 380ms after the boss takes damage (never under reduced motion). */
  bossFlash = $state(false);
  private flashTimer: ReturnType<typeof setTimeout> | null = null;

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
    this.pending[date] = { ...this.pending[date], note };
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
    const claimed = this.recaps[date]?.hearth_claimed || this.pending[date]?.hearth || false;
    if (!canClaimHearth(date, today, claimed)) return;

    this.pending[date] = { ...this.pending[date], hearth: true };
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
    if (salo.queuedCount !== 0) return;
    const next = pendingAfterSync(this.pending, this.recaps);
    if (Object.keys(next).length !== Object.keys(this.pending).length) this.pending = next;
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
