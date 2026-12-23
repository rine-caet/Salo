import type {
  AdminSettingsDto,
  AdminUserDto,
  AuthResponse,
  AuthUserDto,
  BaseUnit,
  CalendarDayResponse,
  CalendarMonthResponse,
  DiaryDayResponse,
  DiaryEntryDto,
  ExerciseEntryDto,
  FoodDto,
  FoodPortion,
  HabitDto,
  HabitPolarity,
  HealthResponse,
  HeroProfileDto,
  HeroResponse,
  ImportedNutritionPreview,
  InviteDto,
  MealSlot,
  MeasureUnit,
  MetActivity,
  NotificationSettingsDto,
  NutrientsPer100,
  PreferencesDto,
  ProfileDto,
  ProfileResponse,
  QuestsSnapshotResponse,
  RecipeDto,
  RecurrenceRule,
  ScoreHabitResponse,
  StatsSummaryResponse,
  TagDto,
  TaskDto,
  TaskKind,
  ToggleTaskResponse,
  UpcomingRemindersResponse,
  WeightHistoryResponse,
  WeightLogDto,
} from './types';
import { createRefresher } from './authRefresh';
import { questsSnapshotPath } from './quests';

const LS_SERVER_URL = 'salo_server_url';
const LS_ACCESS_TOKEN = 'salo_access_token';
const LS_REFRESH_TOKEN = 'salo_refresh_token';
const LS_USER = 'salo_user';

export function isNativeApp(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

export function normalizeServerUrl(raw: string): string {
  let clean = raw.trim().replace(/\/+$/, '');
  if (!clean) return '';
  clean = clean.replace(/\/api\/v1\/health$/i, '').replace(/\/+$/, '');
  if (/^https?:\/\//i.test(clean)) return clean;

  const hostOnly = clean.split('/')[0] ?? '';
  const hasPort = /:\d+$/.test(hostOnly);
  const isIpv4 = /^\d{1,3}(\.\d{1,3}){3}(:\d+)?$/.test(hostOnly);
  if (hostOnly.endsWith('.ts.net') || (!hasPort && !isIpv4)) {
    return `https://${clean}`;
  }
  return `http://${clean}`;
}

export function getServerUrl(): string {
  return normalizeServerUrl(localStorage.getItem(LS_SERVER_URL) ?? '');
}

export function setServerUrl(url: string): void {
  const clean = normalizeServerUrl(url);
  if (clean) localStorage.setItem(LS_SERVER_URL, clean);
  else localStorage.removeItem(LS_SERVER_URL);
}

export function getStoredSession(): {
  accessToken: string | null;
  refreshToken: string | null;
  user: AuthUserDto | null;
} {
  const rawUser = localStorage.getItem(LS_USER);
  let user: AuthUserDto | null = null;
  if (rawUser) {
    try {
      user = JSON.parse(rawUser) as AuthUserDto;
    } catch {
      user = null;
    }
  }
  return {
    accessToken: localStorage.getItem(LS_ACCESS_TOKEN),
    refreshToken: localStorage.getItem(LS_REFRESH_TOKEN),
    user,
  };
}

export function saveSession(auth: AuthResponse): void {
  localStorage.setItem(LS_ACCESS_TOKEN, auth.access_token);
  localStorage.setItem(LS_REFRESH_TOKEN, auth.refresh_token);
  localStorage.setItem(LS_USER, JSON.stringify(auth.user));
}

export function clearSession(): void {
  localStorage.removeItem(LS_ACCESS_TOKEN);
  localStorage.removeItem(LS_REFRESH_TOKEN);
  localStorage.removeItem(LS_USER);
}

export class ApiError extends Error {
  constructor(
    public status: number,
    message: string,
  ) {
    super(message);
  }
}

let sessionExpiredHandler: (() => void) | null = null;

/** Called when the server refuses the stored refresh token: the session has ended. */
export function onSessionExpired(fn: (() => void) | null): void {
  sessionExpiredHandler = fn;
}

const tryRefreshToken = createRefresher({
  readRefreshToken: () => getStoredSession().refreshToken,
  post: (token) =>
    fetch(`${getServerUrl()}/api/v1/auth/refresh`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ refresh_token: token }),
    }),
  save: (body) => saveSession(body as AuthResponse),
  clear: clearSession,
  onExpired: () => sessionExpiredHandler?.(),
});

export async function request<T>(
  path: string,
  init: RequestInit = {},
  retryOn401 = true,
): Promise<T> {
  const { accessToken } = getStoredSession();
  const headers = new Headers(init.headers);
  if (init.body && !headers.has('Content-Type')) {
    headers.set('Content-Type', 'application/json');
  }
  if (accessToken) {
    headers.set('Authorization', `Bearer ${accessToken}`);
  }

  const resp = await fetch(`${getServerUrl()}${path}`, { ...init, headers });
  if (resp.status === 401 && retryOn401) {
    const ok = await tryRefreshToken();
    if (ok) return request<T>(path, init, false);
  }

  if (!resp.ok) {
    let msg = `Request failed (${resp.status})`;
    try {
      const errBody = (await resp.json()) as { error?: string };
      if (errBody.error) msg = errBody.error;
    } catch {
      // ignore
    }
    throw new ApiError(resp.status, msg);
  }

  return (await resp.json()) as T;
}

export const api = {
  testServer: async (rawUrl: string): Promise<HealthResponse> => {
    const base = normalizeServerUrl(rawUrl);
    if (!base) {
      throw new ApiError(0, 'Enter a server address (for example 192.168.1.42:8080)');
    }
    const resp = await fetch(`${base}/api/v1/health`, {
      signal: AbortSignal.timeout(6000),
    });
    if (!resp.ok) {
      throw new ApiError(resp.status, `Server responded with HTTP ${resp.status}`);
    }
    return (await resp.json()) as HealthResponse;
  },

  health: () => request<HealthResponse>('/api/v1/health', {}, false),

  register: async (username: string, password: string, inviteCode?: string) => {
    const auth = await request<AuthResponse>(
      '/api/v1/auth/register',
      {
        method: 'POST',
        body: JSON.stringify({
          username,
          password,
          invite_code: inviteCode || null,
        }),
      },
      false,
    );
    saveSession(auth);
    return auth;
  },

  login: async (username: string, password: string) => {
    const auth = await request<AuthResponse>(
      '/api/v1/auth/login',
      {
        method: 'POST',
        body: JSON.stringify({ username, password }),
      },
      false,
    );
    saveSession(auth);
    return auth;
  },

  logout: async () => {
    const { refreshToken } = getStoredSession();
    if (refreshToken) {
      try {
        await request('/api/v1/auth/logout', {
          method: 'POST',
          body: JSON.stringify({ refresh_token: refreshToken }),
        });
      } catch {
        // ignore network failures on signout
      }
    }
    clearSession();
  },

  /** Needs the current password; the reply is a fresh session (other devices are signed out). */
  changePassword: async (currentPassword: string, newPassword: string) => {
    const auth = await request<AuthResponse>('/api/v1/auth/password', {
      method: 'POST',
      body: JSON.stringify({ current_password: currentPassword, new_password: newPassword }),
    });
    saveSession(auth);
    return auth;
  },

  listUsers: () => request<AdminUserDto[]>('/api/v1/admin/users'),
  resetUserPassword: (id: string) =>
    request<{ temporary_password: string }>(
      `/api/v1/admin/users/${encodeURIComponent(id)}/reset-password`,
      { method: 'POST' },
    ),

  createInvite: () => request<InviteDto>('/api/v1/auth/invites', { method: 'POST' }),
  listInvites: () => request<InviteDto[]>('/api/v1/auth/invites'),

  getProfile: () => request<ProfileResponse>('/api/v1/profile'),
  putProfile: (profile: ProfileDto) =>
    request<ProfileResponse>('/api/v1/profile', {
      method: 'PUT',
      body: JSON.stringify(profile),
    }),

  getPreferences: () => request<PreferencesDto>('/api/v1/preferences'),
  putPreferences: (p: Partial<Omit<PreferencesDto, 'updated_at'>>) =>
    request<PreferencesDto>('/api/v1/preferences', {
      method: 'PUT',
      body: JSON.stringify(p),
    }),

  searchFoods: (q: string, includeExternal = true) =>
    request<FoodDto[]>(
      `/api/v1/foods/search?q=${encodeURIComponent(q)}&include_external=${includeExternal}`,
    ),
  searchOnlineFoods: (q: string) =>
    request<FoodDto[]>(`/api/v1/foods/search-online?q=${encodeURIComponent(q)}`),
  importFoodUrl: (url: string) =>
    request<ImportedNutritionPreview>('/api/v1/foods/import-url', {
      method: 'POST',
      body: JSON.stringify({ url }),
    }),
  lookupBarcode: (code: string) =>
    request<FoodDto>(`/api/v1/foods/barcode/${encodeURIComponent(code)}`),
  recentFoods: () => request<FoodDto[]>('/api/v1/foods/recent'),
  createCustomFood: (payload: {
    name: string;
    brand: string | null;
    barcode: string | null;
    base_unit: BaseUnit;
    nutrients_per_100: NutrientsPer100;
    portions: FoodPortion[];
  }) =>
    request<FoodDto>('/api/v1/foods/custom', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),

  listRecipes: () => request<RecipeDto[]>('/api/v1/recipes'),
  createRecipe: (payload: {
    name: string;
    servings_count: number;
    total_cooked_weight_g: number | null;
    notes: string | null;
    ingredients: Array<{
      food_id: string;
      amount: number;
      portion_label: string;
      unit: MeasureUnit;
    }>;
  }) =>
    request<RecipeDto>('/api/v1/recipes', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  deleteRecipe: (id: string) =>
    request<{ deleted: boolean }>(`/api/v1/recipes/${encodeURIComponent(id)}`, {
      method: 'DELETE',
    }),

  getDiaryDay: (date: string) => request<DiaryDayResponse>(`/api/v1/diary/${date}`),
  createDiaryEntry: (payload: {
    client_uuid: string;
    logged_date: string;
    meal_slot: MealSlot;
    food_id: string;
    portion_label: string;
    amount: number;
    unit: MeasureUnit;
  }) =>
    request<DiaryEntryDto>('/api/v1/diary/entries', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  quickAddDiary: (payload: {
    client_uuid: string;
    logged_date: string;
    meal_slot: MealSlot;
    label: string | null;
    kcal: number;
    protein_g: number | null;
    carbs_g: number | null;
    fat_g: number | null;
  }) =>
    request<DiaryEntryDto>('/api/v1/diary/quick-add', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  patchDiaryEntry: (id: string, payload: { meal_slot?: MealSlot; amount?: number }) =>
    request<DiaryEntryDto>(`/api/v1/diary/entries/${encodeURIComponent(id)}`, {
      method: 'PATCH',
      body: JSON.stringify(payload),
    }),
  deleteDiaryEntry: (id: string) =>
    request<{ deleted: boolean }>(`/api/v1/diary/entries/${encodeURIComponent(id)}`, {
      method: 'DELETE',
    }),
  copyDay: (fromDate: string, toDate: string) =>
    request<{ copied: number }>('/api/v1/diary/copy-day', {
      method: 'POST',
      body: JSON.stringify({ from_date: fromDate, to_date: toDate }),
    }),

  listActivities: () => request<MetActivity[]>('/api/v1/activities'),
  createExerciseEntry: (payload: {
    client_uuid: string;
    logged_date: string;
    activity_name: string;
    met_value: number | null;
    duration_min: number;
    calories_burned: number | null;
  }) =>
    request<ExerciseEntryDto>('/api/v1/exercise/entries', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  deleteExerciseEntry: (id: string) =>
    request<{ deleted: boolean }>(`/api/v1/exercise/entries/${encodeURIComponent(id)}`, {
      method: 'DELETE',
    }),

  syncBatch: (operations: unknown[]) =>
    request<{ processed: number; skipped_duplicates: number; errors: string[] }>(
      '/api/v1/sync/batch',
      {
        method: 'POST',
        body: JSON.stringify({ operations }),
      },
    ),

  getWeights: (days = 90) => request<WeightHistoryResponse>(`/api/v1/weight?days=${days}`),
  postWeight: (payload: {
    client_uuid: string;
    logged_date: string;
    weight_kg: number;
    note: string | null;
  }) =>
    request<WeightLogDto>('/api/v1/weight', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  getStatsSummary: (days = 7) =>
    request<StatsSummaryResponse>(`/api/v1/stats/summary?days=${days}`),

  getAdminSettings: () => request<AdminSettingsDto>('/api/v1/admin/settings'),
  putAdminSettings: (usdaApiKey: string | null) =>
    request<AdminSettingsDto>('/api/v1/admin/settings', {
      method: 'PUT',
      body: JSON.stringify({ usda_api_key: usdaApiKey }),
    }),

  downloadExport: async (format: 'json' | 'csv') => {
    const { accessToken } = getStoredSession();
    const resp = await fetch(`${getServerUrl()}/api/v1/export/${format}`, {
      headers: accessToken ? { Authorization: `Bearer ${accessToken}` } : {},
    });
    if (!resp.ok) throw new ApiError(resp.status, 'Export failed');
    const blob = await resp.blob();
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = format === 'json' ? 'salo-export.json' : 'salo-diary.csv';
    a.click();
    URL.revokeObjectURL(url);
  },

  // --- Salo Quests & Pixel Hero ---

  getHero: () => request<HeroResponse>('/api/v1/hero'),
  putHeroAvatar: (payload: {
    hero_name?: string;
    skin_tone?: string;
    hair_style?: string;
    hair_color?: string;
    outfit?: string;
    hat?: string | null;
    accessory?: string | null;
    pet?: string | null;
    custom_pixel_grid?: (string | null)[][] | null;
  }) =>
    request<HeroProfileDto>('/api/v1/hero/avatar', {
      method: 'PUT',
      body: JSON.stringify(payload),
    }),
  buyShopItem: (itemId: string, equip = true) =>
    request<HeroProfileDto>('/api/v1/hero/shop/buy', {
      method: 'POST',
      body: JSON.stringify({ item_id: itemId, equip }),
    }),
  putHeroSettings: (payload: {
    hero_name?: string;
    nutrition_only_mode?: boolean;
    enable_hp_penalty?: boolean;
  }) =>
    request<HeroProfileDto>('/api/v1/hero/settings', {
      method: 'PUT',
      body: JSON.stringify(payload),
    }),

  listTags: () => request<TagDto[]>('/api/v1/tags'),
  createTag: (payload: { id?: string; name: string; color_hex?: string }) =>
    request<TagDto>('/api/v1/tags', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  deleteTag: (id: string) =>
    request<{ deleted: boolean }>(`/api/v1/tags/${encodeURIComponent(id)}`, {
      method: 'DELETE',
    }),

  listHabits: (includeArchived = false) =>
    request<HabitDto[]>(`/api/v1/habits?include_archived=${includeArchived}`),
  createHabit: (payload: {
    id?: string;
    title: string;
    notes?: string | null;
    polarity?: HabitPolarity;
  }) =>
    request<HabitDto>('/api/v1/habits', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  updateHabit: (
    id: string,
    payload: {
      title?: string;
      notes?: string | null;
      polarity?: HabitPolarity;
      archived?: boolean;
    },
  ) =>
    request<HabitDto>(`/api/v1/habits/${encodeURIComponent(id)}`, {
      method: 'PUT',
      body: JSON.stringify(payload),
    }),
  deleteHabit: (id: string) =>
    request<{ deleted: boolean }>(`/api/v1/habits/${encodeURIComponent(id)}`, {
      method: 'DELETE',
    }),
  scoreHabit: (id: string, direction: 'up' | 'down', date?: string, clientLogId?: string) =>
    request<ScoreHabitResponse>(`/api/v1/habits/${encodeURIComponent(id)}/score`, {
      method: 'POST',
      body: JSON.stringify({
        direction,
        date: date ?? null,
        client_log_id: clientLogId ?? null,
      }),
    }),

  listTasks: (params?: {
    kind?: TaskKind;
    tag_id?: string;
    include_completed?: boolean;
    include_archived?: boolean;
    date?: string;
  }) => {
    const q = new URLSearchParams();
    if (params?.kind) q.set('kind', params.kind);
    if (params?.tag_id) q.set('tag_id', params.tag_id);
    if (params?.include_completed !== undefined) {
      q.set('include_completed', String(params.include_completed));
    }
    if (params?.include_archived !== undefined) {
      q.set('include_archived', String(params.include_archived));
    }
    if (params?.date) q.set('date', params.date);
    const qs = q.toString();
    return request<TaskDto[]>(`/api/v1/tasks${qs ? `?${qs}` : ''}`);
  },
  createTask: (payload: {
    id?: string;
    kind: TaskKind;
    title: string;
    notes?: string | null;
    due_date?: string | null;
    recurrence?: RecurrenceRule | null;
    tag_ids?: string[];
  }) =>
    request<TaskDto>('/api/v1/tasks', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  updateTask: (
    id: string,
    payload: {
      title?: string;
      notes?: string | null;
      due_date?: string | null;
      recurrence?: RecurrenceRule | null;
      archived?: boolean;
      tag_ids?: string[];
    },
  ) =>
    request<TaskDto>(`/api/v1/tasks/${encodeURIComponent(id)}`, {
      method: 'PUT',
      body: JSON.stringify(payload),
    }),
  deleteTask: (id: string) =>
    request<{ deleted: boolean }>(`/api/v1/tasks/${encodeURIComponent(id)}`, {
      method: 'DELETE',
    }),
  toggleTask: (id: string, payload?: { date?: string; completed?: boolean }) =>
    request<ToggleTaskResponse>(`/api/v1/tasks/${encodeURIComponent(id)}/toggle`, {
      method: 'POST',
      body: JSON.stringify(payload ?? {}),
    }),

  getCalendarMonth: (year: number, month: number) =>
    request<CalendarMonthResponse>(`/api/v1/calendar/${year}/${month}`),
  getCalendarDay: (date: string) =>
    request<CalendarDayResponse>(`/api/v1/calendar/day/${encodeURIComponent(date)}`),
  getQuestsSnapshot: (today: string) => request<QuestsSnapshotResponse>(questsSnapshotPath(today)),

  getNotificationSettings: () =>
    request<NotificationSettingsDto>('/api/v1/notifications/settings'),
  putNotificationSettings: (payload: {
    enabled?: boolean;
    lead_days?: number;
    remind_tags?: string[];
    notify_hour?: number;
    ntfy_url?: string | null;
  }) =>
    request<NotificationSettingsDto>('/api/v1/notifications/settings', {
      method: 'PUT',
      body: JSON.stringify(payload),
    }),
  getUpcomingReminders: () =>
    request<UpcomingRemindersResponse>('/api/v1/notifications/upcoming'),
  sendTestNotification: () =>
    request<{ ok: boolean; delivered_via: string; upcoming_count: number }>(
      '/api/v1/notifications/test',
      { method: 'POST' },
    ),
};
