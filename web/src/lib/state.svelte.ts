import {
  api,
  ApiError,
  clearSession,
  getServerUrl,
  getStoredSession,
  isNativeApp,
  onSessionExpired,
  setServerUrl,
} from './api';
import { coerceTab, DEFAULT_PREFERENCES, restorePreferences, type TabId } from './appearance';
import { isServerTooOld, readyToSend, ServerTooOldError, syncGate } from './serverVersion';
import { diaryReplyAction } from './diet';
import { rpgToast } from './hero';
import { computeLocalUpcomingReminders } from './localRpg';
import { syncLocalQuestNotifications } from './notifications';
import { createProfileSaver } from './profileSaver';
import { createResetHooks, createSessionEpoch, signOutSteps, type ResetHook } from './session';
import { loadServerCopy } from './outbox';
import {
  cacheDiaryDay,
  cacheFoods,
  clearLocalCaches,
  clearSyncRejected,
  dropQueuedOps,
  enqueueSyncOp,
  flushSyncQueue,
  getCachedDiaryDay,
  getKvCache,
  getQueueCount,
  getSyncRejected,
  hasQueuedOp,
  saveKvCache,
  setOutboxUser,
  type FlushResult,
  type SyncOpType,
} from './offline';
import { normalizeQuestsSnapshot } from './quests';
import type {
  AuthUserDto,
  DiaryDayResponse,
  DiaryEntryDto,
  ExerciseEntryDto,
  HabitDto,
  HealthResponse,
  HeroProfileDto,
  NutritionTargets,
  PixelShopItem,
  PreferencesDto,
  ProfileDto,
  QuestsSnapshotResponse,
  RpgDeltaResult,
  StatsSummaryResponse,
  TagDto,
  TaskDto,
  UpcomingReminderDto,
  WeightLogDto,
} from './types';
import { todayIsoDate } from './units';

const LS_PREFS = 'salo_prefs';
// 0.1.x keys: the theme is read once into the preferences, then both are removed.
const LS_LEGACY_THEME = 'salo_theme';
const LS_LEGACY_APP_MODE = 'salo_app_mode';
// The user whose copies the device caches hold; another account signing in clears them first.
const LS_CACHE_OWNER = 'salo_cache_owner';
/** The signed-in user's copies in localStorage, cleared with the IndexedDB caches. */
const LS_USER_CACHES = ['salo_cached_profile', 'salo_cached_recipes', 'salo_notified_keys', LS_CACHE_OWNER];

const hasStorage = typeof localStorage !== 'undefined';

class SaloStore {
  ready = $state(false);
  needsServerSetup = $state(false);
  hasUsers = $state(true);
  user = $state<AuthUserDto | null>(null);
  /**
   * The server ended this device's session (a password change or reset, say): the sign-in
   * screen shows with a note. The outbox and the device copies stay for the same user's
   * next sign-in; another account signing in clears the copies as usual.
   */
  sessionExpired = $state(false);
  profile = $state<ProfileDto | null>(null);
  targets = $state<NutritionTargets | null>(null);
  activeDate = $state(todayIsoDate());
  diary = $state<DiaryDayResponse | null>(null);
  loadingDiary = $state(false);
  refreshing = $state(false);
  syncing = $state(false);
  refreshVersion = $state(0);
  online = $state(typeof navigator !== 'undefined' ? navigator.onLine : true);
  queuedCount = $state(0);
  /** The last flush failed (offline, server error); the next one that succeeds clears it. */
  syncFailed = $state(false);
  /** Changes the server refused for this user, kept in the `sync_rejected` record. */
  syncRejectedCount = $state(0);
  // From the last successful health response; null until one arrives (0.1.x servers send no level).
  serverVersion = $state<string | null>(null);
  serverApiLevel = $state<number | null>(null);
  // Set only by a health response (never by a failed call), so offline never shows the gate.
  serverTooOld = $state(false);
  // Appearance and Body preferences: the device copy applies at once; the server's copy
  // replaces it after login unless a local change is still queued.
  preferences = $state<PreferencesDto>(
    restorePreferences(
      hasStorage ? localStorage.getItem(LS_PREFS) : null,
      hasStorage ? localStorage.getItem(LS_LEGACY_THEME) : null,
    ),
  );
  /** Every fresh start opens on Home; the last tab is not restored. */
  activeTab = $state<TabId>('home');

  // Local-first canonical state for Quests, Hero, Tags & Progress
  heroProfile = $state<HeroProfileDto | null>(null);
  shopCatalog = $state<PixelShopItem[]>([]);
  tags = $state<TagDto[]>([]);
  habits = $state<HabitDto[]>([]);
  tasks = $state<TaskDto[]>([]);
  dailyCompletions = $state<Record<string, string[]>>({});
  upcomingReminders = $state<UpcomingReminderDto[]>([]);
  weights = $state<WeightLogDto[]>([]);
  statsSummary = $state<StatsSummaryResponse | null>(null);
  notifLeadDays = $state(7);
  notifRemindTags = $state<string[]>(['urgent', 'important']);
  questsVersion = $state(0);
  // +1 when a sync that sent changes, or had some refused, has drained the queue and reloaded.
  syncVersion = $state(0);
  nutritionOnly = $derived(this.heroProfile?.nutrition_only_mode ?? false);

  toastMsg = $state<string | null>(null);
  toastUndo = $state<(() => void | Promise<void>) | null>(null);
  private toastTimer: ReturnType<typeof setTimeout> | null = null;
  private syncTimer: ReturnType<typeof setTimeout> | null = null;
  private backoffMs = 5000;
  private preferenceEdits = 0;
  // Ends at sign-out and account switches, so answers for the old user are dropped.
  private session = createSessionEpoch();
  private resetHooks = createResetHooks();
  /** Store reloads to run after the server refused ops (`onRefused`). */
  private refusalReloads = new Set<() => Promise<void>>();
  /** A flush had refusals that the `onRefused` stores have not reloaded over yet. */
  private refusalsToReconcile = false;
  // A notice waiting for an Undo toast to close, rather than replacing it.
  private pendingNotice: string | null = null;
  // Sign-out's own logout call may find the session already gone: that is not an expiry.
  private signingOut = false;

  setTab(t: TabId) {
    this.activeTab = coerceTab(t, this.nutritionOnly);
  }

  /** Nutrition-only hides Plan and Hero; leave them for Home if one is open. */
  private keepTabVisible() {
    if (coerceTab(this.activeTab, this.nutritionOnly) !== this.activeTab) this.setTab('home');
  }

  private setPreferencesLocal(next: PreferencesDto) {
    this.preferences = next;
    localStorage.setItem(LS_PREFS, JSON.stringify(next));
  }

  async savePreferences(patch: Partial<Omit<PreferencesDto, 'updated_at'>>) {
    this.preferenceEdits += 1;
    this.setPreferencesLocal({ ...this.preferences, ...patch });
    await this.commitMutation('put_preferences', patch);
  }

  async loadPreferences() {
    const live = this.session.capture();
    const editsBefore = this.preferenceEdits;
    try {
      const server = await api.getPreferences();
      // A local change made meanwhile, or still queued, is newer than this copy.
      if (this.preferenceEdits !== editsBefore || (await hasQueuedOp('put_preferences'))) return;
      if (!live()) return;
      // Checked field by field, so a mode this build does not know falls back to Auto.
      this.setPreferencesLocal(restorePreferences(JSON.stringify(server), null));
    } catch {
      // offline or an older server: keep the local copy
    }
  }

  /** First start after 0.1.x: keep the mapped theme, tell the server, drop the old keys. */
  private async retireLegacyAppearance() {
    const legacyTheme = localStorage.getItem(LS_LEGACY_THEME);
    const hadSavedCopy = localStorage.getItem(LS_PREFS) !== null;
    localStorage.removeItem(LS_LEGACY_THEME);
    localStorage.removeItem(LS_LEGACY_APP_MODE);
    if (legacyTheme !== null && !hadSavedCopy && this.preferences.theme !== 'walnut') {
      await this.savePreferences({ theme: this.preferences.theme });
    }
  }

  toast(msg: string, opts?: { undo?: () => void | Promise<void> }) {
    this.toastMsg = msg;
    this.toastUndo = opts?.undo ?? null;
    if (this.toastTimer) clearTimeout(this.toastTimer);
    this.toastTimer = setTimeout(
      () => this.clearToast(),
      this.toastUndo ? 5000 : 2400,
    );
  }

  clearToast() {
    if (this.toastTimer) clearTimeout(this.toastTimer);
    this.toastTimer = null;
    this.toastMsg = null;
    this.toastUndo = null;
    const notice = this.pendingNotice;
    this.pendingNotice = null;
    if (notice) this.toast(notice);
  }

  /** A toast that waits for an open Undo toast to close instead of replacing it. */
  private notify(msg: string) {
    if (this.toastUndo) this.pendingNotice = msg;
    else this.toast(msg);
  }

  /** The server refused the stored refresh token: back to sign-in, keeping the outbox. */
  private expireSession() {
    if (!this.user || this.signingOut) return;
    this.endSession();
    this.user = null;
    this.syncing = false;
    this.refreshing = false;
    this.sessionExpired = true;
  }

  async init() {
    onSessionExpired(() => this.expireSession());
    // Ops queued before sign-in (the legacy appearance push) belong to the stored session's user.
    setOutboxUser(getStoredSession().user?.id ?? null);
    await this.retireLegacyAppearance();
    this.queuedCount = await getQueueCount();

    window.addEventListener('online', () => {
      this.online = true;
      this.backoffMs = 5000;
      void this.syncAfterReconnect();
    });
    window.addEventListener('offline', () => {
      this.online = false;
    });
    document.addEventListener('visibilitychange', () => {
      if (document.visibilityState === 'visible' && this.user && this.queuedCount > 0) {
        void this.syncNow(true);
      }
    });

    if (isNativeApp() && !getServerUrl()) {
      this.needsServerSetup = true;
      this.ready = true;
      return;
    }

    await this.checkHealth();
    // A server too old for this app gets no further requests; the gate shows instead.
    if (!this.serverTooOld) await this.resumeSession();

    this.ready = true;
  }

  /** Back online: asks the server's health first, so a server too old for this app gets no ops. */
  private async syncAfterReconnect() {
    await this.checkHealth();
    await this.syncNow(true);
  }

  /** Signs back in from the stored session, behind the loading screen, if no one is signed in. */
  private async resumeSession() {
    const session = getStoredSession();
    if (this.user || !session.accessToken || !session.user) return;
    this.ready = false;
    try {
      this.user = session.user;
      await this.loadAfterAuth();
    } finally {
      this.ready = true;
    }
  }

  /** Refuses a server too old for this app (ServerTooOldError) and keeps the saved address. */
  async connectServer(rawUrl: string) {
    const h = await api.testServer(rawUrl);
    if (isServerTooOld(h)) throw new ServerTooOldError(h.version);
    setServerUrl(rawUrl);
    this.hasUsers = h.has_users;
    this.noteServerHealth(h);
    this.online = true;
    this.needsServerSetup = false;
    await this.resumeSession();
    return h;
  }

  private noteServerHealth(h: HealthResponse) {
    this.serverVersion = h.version;
    this.serverApiLevel = h.api_level ?? null;
    this.serverTooOld = isServerTooOld(h);
  }

  /**
   * The too-old gate's Retry: asks the server again and, once it is new enough, enters the
   * app as a cold start would. False while the server is unreachable or still too old.
   */
  async recheckServer(): Promise<boolean> {
    if (!(await this.checkHealth()) || this.serverTooOld) return false;
    await this.resumeSession();
    return true;
  }

  /** Asks the server for its health; false when it cannot be reached. */
  async checkHealth(): Promise<boolean> {
    try {
      const h = await api.health();
      this.hasUsers = h.has_users;
      this.noteServerHealth(h);
      this.online = true;
      return true;
    } catch {
      this.online = false;
      return false;
    }
  }

  /**
   * Sends the profile with `patch` applied and takes the server's profile and targets.
   * Saves run one at a time, each on the profile as the earlier ones left it. A patch that
   * depends on the profile (a toggle, one custom macro) is a function of it, read when its save
   * runs, so quick edits do not undo each other. Needs the server; a failure rejects and leaves
   * the profile as it was.
   */
  saveProfile = createProfileSaver({
    current: () => this.profile,
    put: (next) => api.putProfile(next),
    accept: (res) => {
      this.profile = res.profile;
      this.targets = res.targets;
      localStorage.setItem('salo_cached_profile', JSON.stringify(res));
    },
    // A save answered after sign-out (or for another account) is dropped and never fails.
    session: () => this.session.capture(),
  });

  private hydrateFromCacheOnly() {
    const cachedProf = localStorage.getItem('salo_cached_profile');
    if (cachedProf) {
      try {
        const parsed = JSON.parse(cachedProf) as {
          profile: ProfileDto | null;
          targets: NutritionTargets | null;
        };
        this.profile = parsed.profile;
        this.targets = parsed.targets;
      } catch {
        // ignore corrupt cache
      }
    }
  }

  private async hydrateIndexedDbCaches() {
    const live = this.session.capture();
    const [cachedDay, snap, cachedWeights, cachedStats] = await Promise.all([
      getCachedDiaryDay(this.activeDate),
      getKvCache<QuestsSnapshotResponse>('quests_snapshot'),
      getKvCache<WeightLogDto[]>('weights_cache'),
      getKvCache<StatsSummaryResponse>('stats_cache'),
    ]);
    if (!live()) return;
    if (cachedDay && !this.diary) {
      this.diary = cachedDay;
    }
    if (snap) {
      this.applySnapshotToState(normalizeQuestsSnapshot(snap));
    }
    if (cachedWeights) {
      this.weights = cachedWeights;
    }
    if (cachedStats) {
      this.statsSummary = cachedStats;
    }
  }

  private applySnapshotToState(snap: QuestsSnapshotResponse) {
    this.tags = snap.tags;
    this.habits = snap.habits;
    this.tasks = snap.tasks;
    this.dailyCompletions = snap.daily_completions;
    this.heroProfile = snap.hero;
    this.shopCatalog = snap.shop_catalog;
    this.upcomingReminders = snap.upcoming_reminders;
    this.keepTabVisible();
  }

  async persistQuestsSnapshotLocal() {
    if (!this.heroProfile) return;
    const snap: QuestsSnapshotResponse = {
      tags: this.tags,
      habits: this.habits,
      tasks: this.tasks,
      daily_completions: this.dailyCompletions,
      hero: this.heroProfile,
      shop_catalog: this.shopCatalog,
      upcoming_reminders: this.upcomingReminders,
    };
    await saveKvCache('quests_snapshot', snap);
  }

  async loadAfterAuth() {
    const session = getStoredSession();
    const userId = session.user?.id ?? null;
    // The device caches hold another account's copies (no sign-out between): clear them first.
    // A 0.1.x device has no owner yet; its caches are this user's.
    const owner = localStorage.getItem(LS_CACHE_OWNER);
    if (userId && owner !== null && owner !== userId) {
      // Anything the reset hooks queue belongs to the old owner and waits for their sign-in.
      setOutboxUser(owner);
      await this.clearUserData();
    }
    this.user = session.user;
    this.sessionExpired = false;
    setOutboxUser(userId);
    if (userId) localStorage.setItem(LS_CACHE_OWNER, userId);
    const live = this.session.capture();

    // 1. Instant local hydration so UI opens in < 10 ms even offline
    this.hydrateFromCacheOnly();
    await this.hydrateIndexedDbCaches();
    if (!live()) return;

    // 2. Drain any pending local changes BEFORE pulling server state
    this.queuedCount = await getQueueCount();
    this.syncRejectedCount = (await getSyncRejected(userId)).length;
    if (!live()) return;
    if (this.queuedCount > 0) {
      await this.syncNow(true);
    }
    if (!live()) return;

    // 3. Reconcile cleanly with server when reachable
    const preferencesLoad = this.loadPreferences();
    try {
      const profRes = await api.getProfile();
      if (!live()) return;
      this.profile = profRes.profile;
      this.targets = profRes.targets;
      localStorage.setItem('salo_cached_profile', JSON.stringify(profRes));
    } catch {
      if (!live()) return;
      this.online = false;
    }

    if (this.profile) {
      await Promise.all([
        this.loadDiary(this.activeDate),
        this.loadQuestsSnapshot(),
        this.loadProgressData(),
        this.loadNotificationPrefs(),
        this.warmFoodCache(),
      ]);
    }
    await preferencesLoad;
  }

  async warmFoodCache() {
    const live = this.session.capture();
    try {
      const [seedFoods, recent] = await Promise.all([
        api.searchFoods('', false),
        api.recentFoods(),
      ]);
      if (!live()) return;
      await cacheFoods([...recent, ...seedFoods]);
    } catch {
      // ignore if offline
    }
  }

  async loadDiary(date: string) {
    if (!this.user) return;
    const live = this.session.capture();
    this.activeDate = date;
    const cached = await getCachedDiaryDay(date);
    if (!live() || this.activeDate !== date) return;
    if (cached) {
      this.diary = cached;
    } else {
      this.loadingDiary = true;
    }

    // If local changes are still queued, avoid overwriting optimistic day state.
    if ((await getQueueCount()) > 0) {
      if (!live() || this.activeDate !== date) return;
      this.loadingDiary = false;
      if (!this.diary || this.diary.date !== date) {
        this.diary = this.buildEmptyDiary(date);
      }
      return;
    }

    try {
      const data = await api.getDiaryDay(date);
      if (!live()) return;
      const queued = await getQueueCount();
      if (!live()) return;
      // A reply for a day the user has left is dropped; a change queued while the request was
      // out is newer than this copy.
      const action = diaryReplyAction({ requested: date, active: this.activeDate, queued });
      if (action === 'drop') return;
      if (action === 'keep-local') {
        if (!this.diary || this.diary.date !== date) {
          this.diary = cached ?? this.buildEmptyDiary(date);
        }
        return;
      }
      this.diary = data;
      this.online = true;
      await cacheDiaryDay(data);
    } catch {
      if (!live() || this.activeDate !== date) return;
      if (!this.diary || this.diary.date !== date) {
        this.diary = cached ?? this.buildEmptyDiary(date);
      }
    } finally {
      if (live() && this.activeDate === date) this.loadingDiary = false;
    }
  }

  private buildEmptyDiary(date: string): DiaryDayResponse {
    return {
      date,
      targets: this.targets
        ? {
            target_kcal: this.targets.target_kcal,
            target_protein: this.targets.protein_g,
            target_carbs: this.targets.carbs_g,
            target_fat: this.targets.fat_g,
            target_fiber: this.targets.fiber_g,
            target_sugar: this.targets.sugar_g,
            target_sodium_mg: this.targets.sodium_mg,
          }
        : null,
      entries: [],
      exercises: [],
      summary: {
        food_kcal: 0,
        protein_g: 0,
        carbs_g: 0,
        fat_g: 0,
        fiber_g: 0,
        sugar_g: 0,
        sodium_mg: 0,
        exercise_kcal: 0,
        include_exercise_in_budget: this.profile?.include_exercise_in_budget ?? false,
        effective_goal_kcal: this.targets?.target_kcal ?? 0,
        remaining_kcal: this.targets?.target_kcal ?? 0,
      },
    };
  }

  /**
   * Takes the server's quests and hero, unless a local change was made or queued while the
   * request was out: a quest ticked meanwhile would otherwise show as un-ticked until the next
   * sync. Skipped while ops are waiting; the sync that sends them loads again.
   */
  async loadQuestsSnapshot() {
    const live = this.session.capture();
    try {
      await loadServerCopy({
        fetch: () => api.getQuestsSnapshot(todayIsoDate()),
        live,
        edits: () => this.questsVersion,
        queued: () => getQueueCount(),
        apply: async (snap) => {
          this.applySnapshotToState(snap);
          await saveKvCache('quests_snapshot', snap);
          void syncLocalQuestNotifications(snap.upcoming_reminders, true);
        },
      });
    } catch {
      // keep cached local state if offline
    }
  }

  async loadProgressData() {
    const live = this.session.capture();
    try {
      await loadServerCopy({
        fetch: () => Promise.all([api.getWeights(90), api.getStatsSummary(7)]),
        live,
        edits: () => this.weights.length,
        queued: () => getQueueCount(),
        apply: async ([w, s]) => {
          this.weights = w.logs;
          this.statsSummary = s;
          await Promise.all([saveKvCache('weights_cache', w.logs), saveKvCache('stats_cache', s)]);
        },
      });
    } catch {
      // keep cached local weights if offline
    }
  }

  async loadNotificationPrefs() {
    const live = this.session.capture();
    try {
      const settings = await api.getNotificationSettings();
      if (!live()) return;
      this.notifLeadDays = settings.lead_days;
      this.notifRemindTags = settings.remind_tags;
      this.recomputeRemindersLocal();
      void syncLocalQuestNotifications(this.upcomingReminders, settings.enabled);
    } catch {
      // ignore if offline
    }
  }

  async loadHero() {
    await this.loadQuestsSnapshot();
  }

  async loadTags() {
    const live = this.session.capture();
    try {
      const tags = await api.listTags();
      if (!live()) return;
      this.tags = tags;
      await this.persistQuestsSnapshotLocal();
    } catch {
      // keep cached tags
    }
  }

  async loadUpcomingReminders() {
    const live = this.session.capture();
    try {
      const res = await api.getUpcomingReminders();
      if (!live()) return;
      this.notifLeadDays = res.lead_days;
      this.notifRemindTags = res.remind_tags;
      this.upcomingReminders = res.reminders;
      void syncLocalQuestNotifications(res.reminders, res.enabled);
    } catch {
      if (live()) this.recomputeRemindersLocal();
    }
  }

  private recomputeRemindersLocal() {
    this.upcomingReminders = computeLocalUpcomingReminders(
      this.tasks,
      this.notifLeadDays,
      this.notifRemindTags,
      todayIsoDate(),
    );
  }

  bumpQuests() {
    this.questsVersion += 1;
    this.recomputeRemindersLocal();
  }

  applyRpgDelta(delta: RpgDeltaResult | null) {
    if (!delta) return;
    if (this.heroProfile) {
      this.heroProfile = {
        ...this.heroProfile,
        level: delta.level,
        xp: delta.xp,
        xp_to_next: delta.xp_to_next,
        coins: delta.coins,
        hp: delta.hp,
        max_hp: delta.max_hp,
      };
    }
    const msg = rpgToast(delta, this.nutritionOnly);
    if (msg) this.toast(msg);
  }

  // --- Durable Local-First Outbox & Background Sync Engine -------------------

  async commitMutation(
    op: SyncOpType,
    payload: Record<string, unknown>,
    opts: { replaceKey?: string } = {},
  ) {
    await enqueueSyncOp(op, payload, opts);
    this.queuedCount = await getQueueCount();
    this.scheduleSync(300);
  }

  scheduleSync(delayMs = 300) {
    if (this.syncTimer) clearTimeout(this.syncTimer);
    this.syncTimer = setTimeout(() => {
      this.syncTimer = null;
      void this.syncNow(true);
    }, delayMs);
  }

  async queueOffline(op: SyncOpType, payload: Record<string, unknown>) {
    await this.commitMutation(op, payload);
    this.online = false;
  }

  /**
   * Sends the signed-in user's waiting ops. A server too old for this app gets none (the gate
   * shows instead). Ops the server refuses are recorded, counted and announced once; they are
   * never resent.
   */
  async syncNow(quiet = false) {
    if (!this.user || syncGate(this.serverApiLevel, this.serverTooOld) === 'stop') return;
    const live = this.session.capture();
    this.syncing = true;
    try {
      // Started offline, so the server's level is unknown: ask first, so no op (add_water
      // above all) reaches a server too old for it. Unreachable counts as a failed sync.
      if (syncGate(this.serverApiLevel, this.serverTooOld) === 'check') {
        if (!(await this.checkHealth())) throw new Error('Salo server unreachable');
        if (!live() || this.serverTooOld) return;
      }
      const { synced, remaining, rejected } = await this.flushOutbox();
      if (!live()) return;
      this.online = true;
      this.syncFailed = false;
      this.backoffMs = 5000;

      if (synced > 0 && !quiet && rejected === 0) {
        this.toast(`Synced ${synced} change${synced === 1 ? '' : 's'}`);
      }
      // Reconcile canonical server state after the batch; a refused op's optimistic change
      // is undone on screen this way too.
      if ((synced > 0 || rejected > 0) && remaining === 0) {
        await Promise.all([
          this.loadDiary(this.activeDate),
          this.loadQuestsSnapshot(),
          this.loadProgressData(),
          this.reloadAfterRefusals(),
        ]);
        this.syncVersion += 1;
      } else if (remaining > 0) {
        // Changes made while this batch was out: send them too.
        this.scheduleSync(300);
      }
    } catch (err) {
      if (!live()) return;
      // A server that answered with an error is reachable: "Not synced" rather than "Offline".
      this.online = err instanceof ApiError;
      this.syncFailed = true;
      this.queuedCount = await getQueueCount();
      if (this.queuedCount > 0) {
        const wait = this.backoffMs;
        this.backoffMs = Math.min(60000, this.backoffMs * 2);
        this.scheduleSync(wait);
      }
    } finally {
      this.syncing = false;
    }
  }

  /** One flush of the signed-in user's ops; refused ones update the count and toast once. */
  private async flushOutbox(announce = true): Promise<FlushResult> {
    const userId = this.user?.id ?? null;
    const live = this.session.capture();
    const result = await flushSyncQueue(userId);
    if (!live()) return result;
    this.queuedCount = result.remaining;
    if (result.rejected > 0) this.refusalsToReconcile = true;
    if (result.rejected > 0 && announce) {
      this.syncRejectedCount = (await getSyncRejected(userId)).length;
      const n = result.rejected;
      this.notify(`${n} change${n === 1 ? '' : 's'} couldn’t sync`);
    }
    return result;
  }

  /**
   * Runs the `onRefused` reloads once the outbox is empty, if a flush had refusals since they
   * last ran; with ops still waiting, the next drained sync runs them.
   */
  private async reloadAfterRefusals() {
    if (!this.refusalsToReconcile || this.refusalReloads.size === 0) return;
    if ((await getQueueCount()) > 0) return;
    this.refusalsToReconcile = false;
    await Promise.allSettled([...this.refusalReloads].map(async (reload) => reload()));
  }

  /** Forgets the record of changes the server refused (Settings › Server & sync). */
  async clearSyncRejected() {
    if (!this.user) return;
    await clearSyncRejected(this.user.id);
    this.syncRejectedCount = 0;
  }

  async refreshAll() {
    if (this.refreshing) return;
    const live = this.session.capture();
    this.refreshing = true;
    try {
      // Asks the server's version first: a server too old for this app gets no ops (the gate
      // shows instead), and an unreachable one shows the offline toast.
      if (!(await this.checkHealth())) throw new Error('Salo server unreachable');
      if (!live() || this.serverTooOld) return;
      if (this.user && (await getQueueCount()) > 0) {
        await this.flushOutbox();
        this.syncFailed = false;
      }
      const profRes = await api.getProfile();
      if (!live()) return;
      this.profile = profRes.profile;
      this.targets = profRes.targets;
      localStorage.setItem('salo_cached_profile', JSON.stringify(profRes));
      await Promise.all([
        this.loadDiary(this.activeDate),
        this.loadQuestsSnapshot(),
        this.loadProgressData(),
        this.loadNotificationPrefs(),
        this.loadPreferences(),
        this.reloadAfterRefusals(),
      ]);
      if (!live()) return;
      this.refreshVersion += 1;
      this.online = true;
      this.backoffMs = 5000;
      this.toast('Refreshed');
    } catch (err) {
      if (!live()) return;
      // A server that answered with an error is reachable.
      this.online = err instanceof ApiError;
      this.toast(this.online ? 'Couldn’t refresh — showing what’s on this device' : 'Offline — showing local data');
    } finally {
      this.refreshing = false;
    }
  }

  // --- Nutrition Diary & Exercise (Instant Local-First) ----------------------

  private recalcDiarySummary(diary: DiaryDayResponse) {
    let food_kcal = 0;
    let protein_g = 0;
    let carbs_g = 0;
    let fat_g = 0;
    let fiber_g = 0;
    let sugar_g = 0;
    let sodium_mg = 0;
    for (const e of diary.entries) {
      food_kcal += e.kcal;
      protein_g += e.protein_g;
      carbs_g += e.carbs_g;
      fat_g += e.fat_g;
      fiber_g += e.fiber_g;
      sugar_g += e.sugar_g;
      sodium_mg += e.sodium_mg;
    }
    const exercise_kcal = diary.exercises.reduce((acc, ex) => acc + ex.calories_burned, 0);
    const baseGoal = diary.targets?.target_kcal ?? this.targets?.target_kcal ?? 0;
    const effective_goal_kcal = diary.summary.include_exercise_in_budget
      ? baseGoal + exercise_kcal
      : baseGoal;
    diary.summary = {
      ...diary.summary,
      food_kcal,
      protein_g,
      carbs_g,
      fat_g,
      fiber_g,
      sugar_g,
      sodium_mg,
      exercise_kcal,
      effective_goal_kcal,
      remaining_kcal: effective_goal_kcal - food_kcal,
    };
  }

  logDiaryEntryOptimistic(
    optimisticEntry: DiaryEntryDto,
    payload: Parameters<typeof api.createDiaryEntry>[0],
  ) {
    if (this.diary && this.diary.date === optimisticEntry.logged_date) {
      this.diary.entries.push(optimisticEntry);
      this.recalcDiarySummary(this.diary);
      void cacheDiaryDay(this.diary);
    }
    void this.commitMutation('upsert_diary', payload as unknown as Record<string, unknown>);
  }

  logQuickAddOptimistic(
    optimisticEntry: DiaryEntryDto,
    payload: Parameters<typeof api.quickAddDiary>[0],
  ) {
    if (this.diary && this.diary.date === optimisticEntry.logged_date) {
      this.diary.entries.push(optimisticEntry);
      this.recalcDiarySummary(this.diary);
      void cacheDiaryDay(this.diary);
    }
    void this.commitMutation('quick_add_diary', payload as unknown as Record<string, unknown>);
  }

  patchDiaryEntryLocal(entry: DiaryEntryDto, nextAmount: number) {
    const validAmount = Math.max(0.05, nextAmount);
    const ratio = validAmount / Math.max(0.0001, entry.amount);
    if (this.diary) {
      this.diary.entries = this.diary.entries.map((e) =>
        e.id === entry.id
          ? {
              ...e,
              amount: validAmount,
              gram_weight: e.gram_weight * ratio,
              kcal: e.kcal * ratio,
              protein_g: e.protein_g * ratio,
              carbs_g: e.carbs_g * ratio,
              fat_g: e.fat_g * ratio,
              fiber_g: e.fiber_g * ratio,
              sugar_g: e.sugar_g * ratio,
              sodium_mg: e.sodium_mg * ratio,
            }
          : e,
      );
      this.recalcDiarySummary(this.diary);
      void cacheDiaryDay(this.diary);
    }
    void this.commitMutation('patch_diary', {
      id: entry.client_uuid ?? entry.id,
      amount: validAmount,
    });
  }

  deleteDiaryEntryLocal(entry: DiaryEntryDto) {
    if (this.diary) {
      this.diary.entries = this.diary.entries.filter((e) => e.id !== entry.id);
      this.recalcDiarySummary(this.diary);
      void cacheDiaryDay(this.diary);
    }
    void this.commitMutation('delete_diary', { id: entry.client_uuid ?? entry.id });
  }

  logExerciseOptimistic(
    optimisticEntry: ExerciseEntryDto,
    payload: Parameters<typeof api.createExerciseEntry>[0],
  ) {
    if (this.diary && this.diary.date === optimisticEntry.logged_date) {
      this.diary.exercises.push(optimisticEntry);
      this.recalcDiarySummary(this.diary);
      void cacheDiaryDay(this.diary);
    }
    void this.commitMutation('upsert_exercise', payload as unknown as Record<string, unknown>);
  }

  deleteExerciseEntryLocal(ex: ExerciseEntryDto) {
    if (this.diary) {
      this.diary.exercises = this.diary.exercises.filter((e) => e.id !== ex.id);
      this.recalcDiarySummary(this.diary);
      void cacheDiaryDay(this.diary);
    }
    void this.commitMutation('delete_exercise', { id: ex.client_uuid ?? ex.id });
  }

  // --- Weight Tracking (Instant Local-First) ---------------------------------

  logWeightLocal(weightKg: number, loggedDate: string) {
    const clientUuid = crypto.randomUUID();
    const optimisticLog: WeightLogDto = {
      id: clientUuid,
      client_uuid: clientUuid,
      logged_date: loggedDate,
      weight_kg: weightKg,
      moving_avg_7d: weightKg,
      note: null,
    };
    this.weights = [...this.weights, optimisticLog];
    if (this.profile) {
      this.profile = { ...this.profile, current_weight_kg: weightKg };
    }
    void saveKvCache('weights_cache', this.weights);
    void this.commitMutation('log_weight', {
      client_uuid: clientUuid,
      logged_date: loggedDate,
      weight_kg: weightKg,
      note: null,
    });
  }

  // --- Tags, Habits, Tasks & Hero (Instant Local-First) ----------------------

  updateHeroAvatarLocal(payload: Parameters<typeof api.putHeroAvatar>[0]) {
    if (!this.heroProfile) return;
    this.heroProfile = {
      ...this.heroProfile,
      hero_name: payload.hero_name ?? this.heroProfile.hero_name,
      skin_tone: payload.skin_tone ?? this.heroProfile.skin_tone,
      hair_style: payload.hair_style ?? this.heroProfile.hair_style,
      hair_color: payload.hair_color ?? this.heroProfile.hair_color,
      outfit: payload.outfit ?? this.heroProfile.outfit,
      hat: payload.hat !== undefined ? payload.hat : this.heroProfile.hat,
      accessory: payload.accessory !== undefined ? payload.accessory : this.heroProfile.accessory,
      pet: payload.pet !== undefined ? payload.pet : this.heroProfile.pet,
      custom_pixel_grid:
        payload.custom_pixel_grid !== undefined
          ? payload.custom_pixel_grid
          : this.heroProfile.custom_pixel_grid,
      updated_at: new Date().toISOString(),
    };
    void this.persistQuestsSnapshotLocal();
    void this.commitMutation('update_hero_avatar', payload as unknown as Record<string, unknown>);
  }

  updateHeroSettingsLocal(payload: {
    hero_name?: string;
    nutrition_only_mode?: boolean;
    enable_hp_penalty?: boolean;
  }) {
    if (!this.heroProfile) return;
    this.heroProfile = {
      ...this.heroProfile,
      hero_name: payload.hero_name ?? this.heroProfile.hero_name,
      nutrition_only_mode:
        payload.nutrition_only_mode ?? this.heroProfile.nutrition_only_mode,
      enable_hp_penalty: payload.enable_hp_penalty ?? this.heroProfile.enable_hp_penalty,
      updated_at: new Date().toISOString(),
    };
    this.keepTabVisible();
    void this.persistQuestsSnapshotLocal();
    void this.commitMutation('update_hero_settings', payload as unknown as Record<string, unknown>);
  }

  /**
   * Signs out (order in `signOutSteps`): this account's waiting changes go out with its token
   * first. If some are still waiting after that (offline, say), nothing else happens and their
   * count comes back, unless `discardUnsynced` is set. Then the session ends, the `onUserReset`
   * hooks run, and what they queued gets one more flush before logout. Everything this device
   * keeps for the account is cleared, except its outbox entries, which wait for its next
   * sign-in (dropped only with `discardUnsynced`), and its `sync_rejected` entries.
   */
  async signOut(opts: { discardUnsynced?: boolean } = {}): Promise<{ signedOut: boolean; unsynced: number }> {
    const userId = this.user?.id ?? null;
    // A server whose version is unknown (started offline) is asked first; too old gets no ops.
    const canFlush = await readyToSend({
      apiLevel: () => this.serverApiLevel,
      tooOld: () => this.serverTooOld,
      check: () => this.checkHealth(),
    });
    this.signingOut = true;
    let res: Awaited<ReturnType<typeof signOutSteps>>;
    try {
      res = await signOutSteps({
        userId,
        discardUnsynced: opts.discardUnsynced === true,
        canFlush,
        flush: () => this.flushOutbox(false),
        queued: () => getQueueCount(userId),
        endSession: () => this.endSession(),
        runResetHooks: () => this.resetHooks.run(),
        logout: () => api.logout(),
        clearLocal: async () => {
          clearSession();
          await this.clearLocalState();
        },
        dropQueued: () => (userId ? dropQueuedOps(userId) : Promise.resolve(0)),
      });
    } finally {
      this.signingOut = false;
    }
    if (!res.signedOut) {
      // The server ended the session during the flush: sign-in keeps the changes for later.
      if (!getStoredSession().refreshToken) {
        this.expireSession();
        return { signedOut: true, unsynced: res.unsynced };
      }
      this.queuedCount = res.unsynced;
      this.scheduleSync(this.backoffMs);
    }
    // After the clear, so the sign-in screen shows it (the record itself is kept).
    if (res.rejected > 0) this.notify(`${res.rejected} change${res.rejected === 1 ? '' : 's'} couldn’t sync`);
    return { signedOut: res.signedOut, unsynced: res.unsynced };
  }

  /**
   * Forgets the signed-in user on this device, for an account switch without sign-out: ends
   * the session, runs the `onUserReset` hooks, then clears the device copies and the store's
   * state (`clearLocalState`). The outbox and the `sync_rejected` record are not touched.
   */
  private async clearUserData() {
    this.endSession();
    await this.resetHooks.run();
    await this.clearLocalState();
  }

  /** Ends the session, so answers still on their way are dropped, and stops timers and toasts. */
  private endSession() {
    this.session.bump();
    if (this.syncTimer) clearTimeout(this.syncTimer);
    this.syncTimer = null;
    this.pendingNotice = null;
    this.clearToast();
  }

  /**
   * Clears the IndexedDB caches (`clearLocalCaches`, which keeps `sync_rejected`), the
   * per-user localStorage copies (LS_USER_CACHES) and the store's state. Only the light mode
   * and window light stay, as device settings for the sign-in screen.
   */
  private async clearLocalState() {
    // A sync a reset hook scheduled must not run after this.
    this.session.bump();
    if (this.syncTimer) clearTimeout(this.syncTimer);
    this.syncTimer = null;
    try {
      await clearLocalCaches();
    } catch {
      // no IndexedDB here: nothing was cached
    }
    for (const key of LS_USER_CACHES) localStorage.removeItem(key);
    const { theme, light_mode, window_light } = this.preferences;
    this.setPreferencesLocal({ ...DEFAULT_PREFERENCES, theme, light_mode, window_light });
    this.preferenceEdits = 0;

    this.user = null;
    this.profile = null;
    this.targets = null;
    this.diary = null;
    this.loadingDiary = false;
    this.activeDate = todayIsoDate();
    this.heroProfile = null;
    this.shopCatalog = [];
    this.tags = [];
    this.habits = [];
    this.tasks = [];
    this.dailyCompletions = {};
    this.upcomingReminders = [];
    this.weights = [];
    this.statsSummary = null;
    this.notifLeadDays = 7;
    this.notifRemindTags = ['urgent', 'important'];
    this.queuedCount = 0;
    this.syncing = false;
    this.syncFailed = false;
    this.syncRejectedCount = 0;
    this.refusalsToReconcile = false;
    this.backoffMs = 5000;
    this.setTab('home');
  }

  /**
   * For per-domain stores (Diet, Workout, Plan, Hero): `fn` runs whenever the signed-in user's
   * data is cleared, on sign-out or when another account signs in on this device. It runs after
   * the session has ended (`captureSession` checks are false) and before the IndexedDB caches
   * and localStorage copies are cleared; sign-out waits for a returned promise. Clear the
   * store's state there. Pending work may be committed there too (`commitMutation`): the op is
   * stamped to the user being signed out, sign-out sends it with their token before logging
   * out, and offline it waits in the outbox for their next sign-in. Returns a function that
   * removes the hook.
   */
  onUserReset(fn: ResetHook): () => void {
    return this.resetHooks.add(fn);
  }

  /**
   * For per-domain stores whose writes go through the outbox (pantry, weight): `reload` reads the
   * store's server copy again after the server refused queued ops, once the outbox has drained,
   * so a refused change leaves the screen. The diary, quests and progress reload on their own.
   * Returns a function that removes it.
   */
  onRefused(reload: () => Promise<void>): () => void {
    this.refusalReloads.add(reload);
    return () => {
      this.refusalReloads.delete(reload);
    };
  }

  /**
   * The current session, for async work: take it before the first await and check it before
   * writing a result. It turns false at sign-out and when another account signs in.
   */
  captureSession(): () => boolean {
    return this.session.capture();
  }
}

export const salo = new SaloStore();
