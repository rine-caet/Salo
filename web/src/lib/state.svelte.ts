import {
  api,
  clearSession,
  getServerUrl,
  getStoredSession,
  isNativeApp,
  setServerUrl,
} from './api';
import { coerceTab, restorePreferences, type TabId } from './appearance';
import { isServerTooOld, ServerTooOldError } from './serverVersion';
import {
  applyLocalHpDamage,
  applyLocalReward,
  computeLocalUpcomingReminders,
  DAILY_COINS,
  DAILY_XP,
  HABIT_COINS,
  HABIT_XP,
  isDueOnDate,
  NEGATIVE_HP_DAMAGE,
  TODO_COINS,
  TODO_XP,
} from './localRpg';
import { syncLocalQuestNotifications } from './notifications';
import {
  cacheDiaryDay,
  cacheFoods,
  enqueueSyncOp,
  flushSyncQueue,
  getCachedDiaryDay,
  getKvCache,
  getQueueCount,
  hasQueuedOp,
  saveKvCache,
  type SyncOpType,
} from './offline';
import type {
  AuthUserDto,
  DiaryDayResponse,
  DiaryEntryDto,
  ExerciseEntryDto,
  HabitDto,
  HabitPolarity,
  HealthResponse,
  HeroProfileDto,
  NutritionTargets,
  PixelShopItem,
  PreferencesDto,
  ProfileDto,
  QuestsSnapshotResponse,
  RecurrenceRule,
  RpgDeltaResult,
  StatsSummaryResponse,
  TagDto,
  TaskDto,
  TaskKind,
  UpcomingReminderDto,
  WeightLogDto,
} from './types';
import { todayIsoDate } from './units';

const LS_PREFS = 'salo_prefs';
const LS_TAB = 'salo_tab';
// 0.1.x keys: the theme is read once into the preferences, then both are removed.
const LS_LEGACY_THEME = 'salo_theme';
const LS_LEGACY_APP_MODE = 'salo_app_mode';

const hasStorage = typeof localStorage !== 'undefined';

class SaloStore {
  ready = $state(false);
  needsServerSetup = $state(false);
  hasUsers = $state(true);
  user = $state<AuthUserDto | null>(null);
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
  activeTab = $state<TabId>(coerceTab(hasStorage ? localStorage.getItem(LS_TAB) : null, false));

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
  nutritionOnly = $derived(this.heroProfile?.nutrition_only_mode ?? false);

  toastMsg = $state<string | null>(null);
  toastUndo = $state<(() => void | Promise<void>) | null>(null);
  private toastTimer: ReturnType<typeof setTimeout> | null = null;
  private syncTimer: ReturnType<typeof setTimeout> | null = null;
  private backoffMs = 5000;
  private preferenceEdits = 0;
  private profileSaves: Promise<unknown> = Promise.resolve();

  setTab(t: TabId) {
    this.activeTab = coerceTab(t, this.nutritionOnly);
    localStorage.setItem(LS_TAB, this.activeTab);
  }

  /** Nutrition-only hides Plan and Hero; leave them for Diet if one is open. */
  private keepTabVisible() {
    if (coerceTab(this.activeTab, this.nutritionOnly) !== this.activeTab) this.setTab('diet');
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
    const editsBefore = this.preferenceEdits;
    try {
      const server = await api.getPreferences();
      // A local change made meanwhile, or still queued, is newer than this copy.
      if (this.preferenceEdits !== editsBefore || (await hasQueuedOp('put_preferences'))) return;
      // Checked field by field, so a mode this build does not know falls back to Auto.
      this.setPreferencesLocal(restorePreferences(JSON.stringify(server), null));
    } catch {
      // offline or an older server: keep the local copy
    }
  }

  /** First start after 0.1.x: keep the mapped light mode, tell the server, drop the old keys. */
  private async retireLegacyAppearance() {
    const legacyTheme = localStorage.getItem(LS_LEGACY_THEME);
    const hadSavedCopy = localStorage.getItem(LS_PREFS) !== null;
    localStorage.removeItem(LS_LEGACY_THEME);
    localStorage.removeItem(LS_LEGACY_APP_MODE);
    if (legacyTheme !== null && !hadSavedCopy && this.preferences.light_mode !== 'auto') {
      await this.savePreferences({ light_mode: this.preferences.light_mode });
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
  }

  async init() {
    await this.retireLegacyAppearance();
    this.queuedCount = await getQueueCount();

    window.addEventListener('online', () => {
      this.online = true;
      this.backoffMs = 5000;
      void this.syncNow(true);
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
   * Saves run one at a time, each on top of the last result, so quick edits do not undo
   * each other. Needs the server; a failure throws and leaves the profile as it was.
   */
  saveProfile(patch: Partial<ProfileDto>): Promise<void> {
    const run = async () => {
      if (!this.profile) return;
      const res = await api.putProfile({ ...this.profile, ...patch });
      this.profile = res.profile;
      this.targets = res.targets;
      localStorage.setItem('salo_cached_profile', JSON.stringify(res));
    };
    const next = this.profileSaves.then(run);
    this.profileSaves = next.catch(() => {});
    return next;
  }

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
    const [cachedDay, snap, cachedWeights, cachedStats] = await Promise.all([
      getCachedDiaryDay(this.activeDate),
      getKvCache<QuestsSnapshotResponse>('quests_snapshot'),
      getKvCache<WeightLogDto[]>('weights_cache'),
      getKvCache<StatsSummaryResponse>('stats_cache'),
    ]);
    if (cachedDay && !this.diary) {
      this.diary = cachedDay;
    }
    if (snap) {
      this.applySnapshotToState(snap);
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

  private async persistQuestsSnapshotLocal() {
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
    this.user = session.user;

    // 1. Instant local hydration so UI opens in < 10 ms even offline
    this.hydrateFromCacheOnly();
    await this.hydrateIndexedDbCaches();

    // 2. Drain any pending local changes BEFORE pulling server state
    this.queuedCount = await getQueueCount();
    if (this.queuedCount > 0) {
      await this.syncNow(true);
    }

    // 3. Reconcile cleanly with server when reachable
    const preferencesLoad = this.loadPreferences();
    try {
      const profRes = await api.getProfile();
      this.profile = profRes.profile;
      this.targets = profRes.targets;
      localStorage.setItem('salo_cached_profile', JSON.stringify(profRes));
    } catch {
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
    try {
      const [seedFoods, recent] = await Promise.all([
        api.searchFoods('', false),
        api.recentFoods(),
      ]);
      await cacheFoods([...recent, ...seedFoods]);
    } catch {
      // ignore if offline
    }
  }

  async loadDiary(date: string) {
    this.activeDate = date;
    const cached = await getCachedDiaryDay(date);
    if (cached) {
      this.diary = cached;
    } else {
      this.loadingDiary = true;
    }

    // If local changes are still queued, avoid overwriting optimistic day state.
    if ((await getQueueCount()) > 0) {
      this.loadingDiary = false;
      if (!this.diary || this.diary.date !== date) {
        this.diary = this.buildEmptyDiary(date);
      }
      return;
    }

    try {
      const data = await api.getDiaryDay(date);
      this.diary = data;
      this.online = true;
      await cacheDiaryDay(data);
    } catch {
      if (!this.diary || this.diary.date !== date) {
        this.diary = cached ?? this.buildEmptyDiary(date);
      }
    } finally {
      this.loadingDiary = false;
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

  async loadQuestsSnapshot() {
    if ((await getQueueCount()) > 0) return;
    try {
      const snap = await api.getQuestsSnapshot();
      this.applySnapshotToState(snap);
      await saveKvCache('quests_snapshot', snap);
      void syncLocalQuestNotifications(snap.upcoming_reminders, true);
    } catch {
      // keep cached local state if offline
    }
  }

  async loadProgressData() {
    if ((await getQueueCount()) > 0) return;
    try {
      const [w, s] = await Promise.all([api.getWeights(90), api.getStatsSummary(7)]);
      this.weights = w.logs;
      this.statsSummary = s;
      await Promise.all([saveKvCache('weights_cache', w.logs), saveKvCache('stats_cache', s)]);
    } catch {
      // keep cached local weights if offline
    }
  }

  async loadNotificationPrefs() {
    try {
      const settings = await api.getNotificationSettings();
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
    try {
      this.tags = await api.listTags();
      await this.persistQuestsSnapshotLocal();
    } catch {
      // keep cached tags
    }
  }

  async loadUpcomingReminders() {
    try {
      const res = await api.getUpcomingReminders();
      this.notifLeadDays = res.lead_days;
      this.notifRemindTags = res.remind_tags;
      this.upcomingReminders = res.reminders;
      void syncLocalQuestNotifications(res.reminders, res.enabled);
    } catch {
      this.recomputeRemindersLocal();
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
    if (delta.leveled_up) {
      this.toast(`Level Up! Lv ${delta.level} (+25 Bonus Coins)`);
    } else if (delta.xp_delta > 0 || delta.coins_delta > 0) {
      this.toast(`+${delta.xp_delta} XP · +${delta.coins_delta} Coins`);
    } else if (delta.hp_delta < 0) {
      this.toast(`${delta.hp_delta} HP`);
    }
  }

  // --- Durable Local-First Outbox & Background Sync Engine -------------------

  private async commitMutation(op: SyncOpType, payload: Record<string, unknown>) {
    await enqueueSyncOp(op, payload);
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

  async syncNow(quiet = false) {
    if (!this.user) return;
    this.syncing = true;
    try {
      const { synced, remaining } = await flushSyncQueue();
      this.queuedCount = remaining;
      this.online = true;
      this.backoffMs = 5000;

      if (synced > 0) {
        if (!quiet) {
          this.toast(`Synced ${synced} change${synced === 1 ? '' : 's'}`);
        }
        // Reconcile canonical server state after batch flush finishes cleanly.
        if (remaining === 0) {
          await Promise.all([
            this.loadDiary(this.activeDate),
            this.loadQuestsSnapshot(),
            this.loadProgressData(),
          ]);
        }
      }
    } catch {
      this.online = false;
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

  async refreshAll() {
    if (this.refreshing) return;
    this.refreshing = true;
    try {
      if ((await getQueueCount()) > 0) {
        const { remaining } = await flushSyncQueue();
        this.queuedCount = remaining;
      }
      const profRes = await api.getProfile();
      this.profile = profRes.profile;
      this.targets = profRes.targets;
      localStorage.setItem('salo_cached_profile', JSON.stringify(profRes));
      await Promise.all([
        this.loadDiary(this.activeDate),
        this.loadQuestsSnapshot(),
        this.loadProgressData(),
        this.loadNotificationPrefs(),
        this.loadPreferences(),
      ]);
      this.refreshVersion += 1;
      this.online = true;
      this.backoffMs = 5000;
      this.toast('Refreshed');
    } catch {
      this.online = false;
      this.toast('Offline — showing local data');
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

  createTagLocal(name: string, colorHex = '#7d2b2b'): TagDto {
    const cleanName = name.trim();
    const existing = this.tags.find((t) => t.name.toLowerCase() === cleanName.toLowerCase());
    if (existing) return existing;

    const tag: TagDto = {
      id: crypto.randomUUID(),
      name: cleanName,
      color_hex: colorHex,
      created_at: new Date().toISOString(),
    };
    this.tags = [...this.tags, tag].sort((a, b) => a.name.localeCompare(b.name));
    void this.persistQuestsSnapshotLocal();
    void this.commitMutation('create_tag', {
      id: tag.id,
      name: tag.name,
      color_hex: tag.color_hex,
    });
    return tag;
  }

  createHabitLocal(payload: {
    title: string;
    notes: string | null;
    polarity: HabitPolarity;
  }): HabitDto {
    const now = new Date().toISOString();
    const habit: HabitDto = {
      id: crypto.randomUUID(),
      title: payload.title.trim(),
      notes: payload.notes?.trim() || null,
      polarity: payload.polarity,
      positive_count: 0,
      negative_count: 0,
      streak: 0,
      archived: false,
      created_at: now,
      updated_at: now,
    };
    this.habits = [habit, ...this.habits];
    this.bumpQuests();
    void this.persistQuestsSnapshotLocal();
    void this.commitMutation('create_habit', {
      id: habit.id,
      title: habit.title,
      notes: habit.notes,
      polarity: habit.polarity,
    });
    return habit;
  }

  updateHabitLocal(
    id: string,
    payload: { title: string; notes: string | null; polarity: HabitPolarity },
  ) {
    const now = new Date().toISOString();
    const cleanTitle = payload.title.trim();
    const cleanNotes = payload.notes?.trim() || null;
    this.habits = this.habits.map((h) =>
      h.id === id
        ? { ...h, title: cleanTitle, notes: cleanNotes, polarity: payload.polarity, updated_at: now }
        : h,
    );
    this.bumpQuests();
    void this.persistQuestsSnapshotLocal();
    void this.commitMutation('update_habit', {
      id,
      title: cleanTitle,
      notes: cleanNotes,
      polarity: payload.polarity,
    });
  }

  deleteHabitLocal(id: string) {
    this.habits = this.habits.filter((h) => h.id !== id);
    this.bumpQuests();
    void this.persistQuestsSnapshotLocal();
    void this.commitMutation('delete_habit', { id });
  }

  scoreHabitLocal(habit: HabitDto, direction: 'up' | 'down', date = todayIsoDate()) {
    const now = new Date().toISOString();
    this.habits = this.habits.map((h) =>
      h.id === habit.id
        ? {
            ...h,
            positive_count: direction === 'up' ? h.positive_count + 1 : h.positive_count,
            negative_count: direction === 'down' ? h.negative_count + 1 : h.negative_count,
            streak: direction === 'up' ? h.streak + 1 : 0,
            updated_at: now,
          }
        : h,
    );

    if (this.heroProfile) {
      const delta =
        direction === 'up'
          ? applyLocalReward(this.heroProfile, HABIT_XP, HABIT_COINS)
          : applyLocalHpDamage(this.heroProfile, NEGATIVE_HP_DAMAGE);
      this.applyRpgDelta(delta);
    }

    this.bumpQuests();
    void this.persistQuestsSnapshotLocal();
    void this.commitMutation('score_habit', {
      id: habit.id,
      direction,
      date,
      client_log_id: crypto.randomUUID(),
    });
  }

  createTaskLocal(payload: {
    kind: TaskKind;
    title: string;
    notes: string | null;
    due_date: string | null;
    recurrence: RecurrenceRule | null;
    tag_ids: string[];
  }): TaskDto {
    const now = new Date().toISOString();
    const today = todayIsoDate();
    const selectedTags = this.tags.filter((t) => payload.tag_ids.includes(t.id));
    const recurrence =
      payload.kind === 'daily' ? payload.recurrence ?? { type: 'daily' } : payload.recurrence;

    const task: TaskDto = {
      id: crypto.randomUUID(),
      kind: payload.kind,
      title: payload.title.trim(),
      notes: payload.notes?.trim() || null,
      due_date: payload.due_date,
      recurrence,
      completed: false,
      completed_on_date: false,
      due_on_date:
        payload.kind === 'daily'
          ? isDueOnDate(recurrence, today)
          : payload.due_date === today,
      completed_at: null,
      archived: false,
      tags: selectedTags,
      created_at: now,
      updated_at: now,
    };

    this.tasks = [task, ...this.tasks];
    this.bumpQuests();
    void this.persistQuestsSnapshotLocal();
    void this.commitMutation('create_task', {
      id: task.id,
      kind: task.kind,
      title: task.title,
      notes: task.notes,
      due_date: task.due_date,
      recurrence: task.recurrence,
      tag_ids: payload.tag_ids,
    });
    return task;
  }

  updateTaskLocal(
    id: string,
    payload: {
      title?: string;
      notes?: string | null;
      due_date?: string | null;
      recurrence?: RecurrenceRule | null;
      tag_ids?: string[];
    },
  ) {
    const now = new Date().toISOString();
    const today = todayIsoDate();

    this.tasks = this.tasks.map((t) => {
      if (t.id !== id) return t;
      const title = payload.title !== undefined ? payload.title.trim() : t.title;
      const notes = payload.notes !== undefined ? payload.notes?.trim() || null : t.notes;
      const due_date = payload.due_date !== undefined ? payload.due_date : t.due_date;
      const recurrence = payload.recurrence !== undefined ? payload.recurrence : t.recurrence;
      const tags =
        payload.tag_ids !== undefined
          ? this.tags.filter((tag) => payload.tag_ids!.includes(tag.id))
          : t.tags;
      const due_on_date =
        t.kind === 'daily' ? isDueOnDate(recurrence, today) : due_date === today;

      return {
        ...t,
        title,
        notes,
        due_date,
        recurrence,
        tags,
        due_on_date,
        updated_at: now,
      };
    });

    this.bumpQuests();
    void this.persistQuestsSnapshotLocal();
    void this.commitMutation('update_task', {
      id,
      ...payload,
    });
  }

  deleteTaskLocal(id: string) {
    this.tasks = this.tasks.filter((t) => t.id !== id);
    const nextCompletions: Record<string, string[]> = {};
    for (const [dateKey, ids] of Object.entries(this.dailyCompletions)) {
      const filtered = ids.filter((x) => x !== id);
      if (filtered.length > 0) nextCompletions[dateKey] = filtered;
    }
    this.dailyCompletions = nextCompletions;
    this.bumpQuests();
    void this.persistQuestsSnapshotLocal();
    void this.commitMutation('delete_task', { id });
  }

  toggleTaskLocal(task: TaskDto, date = todayIsoDate()) {
    const now = new Date().toISOString();
    const today = todayIsoDate();
    let wantDone = false;
    let shouldReward = false;

    if (task.kind === 'daily') {
      const existingList = this.dailyCompletions[date] ?? [];
      const alreadyDone = existingList.includes(task.id);
      wantDone = !alreadyDone;
      const updatedList = wantDone
        ? [...existingList, task.id]
        : existingList.filter((id) => id !== task.id);

      this.dailyCompletions = {
        ...this.dailyCompletions,
        [date]: updatedList,
      };
      if (wantDone) shouldReward = true;

      if (date === today) {
        this.tasks = this.tasks.map((t) =>
          t.id === task.id ? { ...t, completed_on_date: wantDone, updated_at: now } : t,
        );
      }
    } else {
      wantDone = !task.completed;
      if (wantDone) shouldReward = true;
      this.tasks = this.tasks.map((t) =>
        t.id === task.id
          ? {
              ...t,
              completed: wantDone,
              completed_on_date: wantDone,
              completed_at: wantDone ? now : null,
              updated_at: now,
            }
          : t,
      );
    }

    if (shouldReward && this.heroProfile) {
      const delta = applyLocalReward(
        this.heroProfile,
        task.kind === 'daily' ? DAILY_XP : TODO_XP,
        task.kind === 'daily' ? DAILY_COINS : TODO_COINS,
      );
      this.applyRpgDelta(delta);
    }

    this.bumpQuests();
    void this.persistQuestsSnapshotLocal();
    void this.commitMutation('toggle_task', {
      id: task.id,
      date,
      completed: wantDone,
    });
  }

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

  async signOut() {
    if (this.syncTimer) clearTimeout(this.syncTimer);
    await api.logout();
    clearSession();
    this.user = null;
    this.profile = null;
    this.targets = null;
    this.diary = null;
    this.heroProfile = null;
    this.shopCatalog = [];
    this.tags = [];
    this.habits = [];
    this.tasks = [];
    this.dailyCompletions = {};
    this.upcomingReminders = [];
    this.weights = [];
    this.statsSummary = null;
    this.setTab('diet');
  }
}

export const salo = new SaloStore();
