//! Pure client-side RPG progression, calendar aggregation, and reminder calculation.
//! Mirrors `crates/salo-core/src/rpg.rs` so offline taps produce instant feedback.

import type {
  CalendarDayResponse,
  CalendarDaySummaryDto,
  CalendarMonthResponse,
  HeroProfileDto,
  RecurrenceRule,
  RpgDeltaResult,
  TaskDto,
  UpcomingReminderDto,
} from './types';

export const HABIT_XP = 10;
export const HABIT_COINS = 4;
export const DAILY_XP = 15;
export const DAILY_COINS = 6;
export const TODO_XP = 20;
export const TODO_COINS = 8;
export const MEAL_XP = 5;
export const MEAL_COINS = 2;
export const EXERCISE_XP = 15;
export const EXERCISE_COINS = 6;
export const LEVEL_UP_BONUS_COINS = 25;
export const NEGATIVE_HP_DAMAGE = 5;

export function xpForNextLevel(level: number): number {
  const lvl = Math.max(1, level);
  return 100 + (lvl - 1) * 50;
}

export function applyLocalReward(
  hero: HeroProfileDto,
  xpGain: number,
  coinGain: number,
): RpgDeltaResult {
  let curLevel = Math.max(1, hero.level);
  let curXp = Math.max(0, hero.xp + xpGain);
  let levelsGained = 0;
  const maxHp = Math.max(1, hero.max_hp);

  while (true) {
    const needed = xpForNextLevel(curLevel);
    if (curXp < needed) break;
    curXp -= needed;
    curLevel += 1;
    levelsGained += 1;
  }

  const leveledUp = levelsGained > 0;
  const totalCoinDelta = coinGain + levelsGained * LEVEL_UP_BONUS_COINS;
  const curCoins = Math.max(0, hero.coins + totalCoinDelta);
  const curHp = leveledUp ? maxHp : Math.max(0, Math.min(maxHp, hero.hp));

  return {
    level: curLevel,
    xp: curXp,
    xp_to_next: xpForNextLevel(curLevel),
    coins: curCoins,
    hp: curHp,
    max_hp: maxHp,
    xp_delta: xpGain,
    coins_delta: totalCoinDelta,
    hp_delta: curHp - hero.hp,
    leveled_up: leveledUp,
    levels_gained: levelsGained,
  };
}

export function applyLocalHpDamage(hero: HeroProfileDto, damage: number): RpgDeltaResult {
  const effective = hero.enable_hp_penalty ? Math.max(0, damage) : 0;
  const maxHp = Math.max(1, hero.max_hp);
  const curHp = Math.max(0, Math.min(maxHp, hero.hp - effective));

  return {
    level: Math.max(1, hero.level),
    xp: Math.max(0, hero.xp),
    xp_to_next: xpForNextLevel(hero.level),
    coins: Math.max(0, hero.coins),
    hp: curHp,
    max_hp: maxHp,
    xp_delta: 0,
    coins_delta: 0,
    hp_delta: curHp - hero.hp,
    leveled_up: false,
    levels_gained: 0,
  };
}

export function isDueOnDate(rule: RecurrenceRule | null, isoDate: string): boolean {
  if (!rule) return false;
  const parts = isoDate.split('-').map(Number);
  if (parts.length !== 3) return false;
  const [y, m, d] = parts;
  if (!y || !m || !d) return false;
  const dt = new Date(y, m - 1, d);
  const dow = dt.getDay();

  switch (rule.type) {
    case 'daily':
      return true;
    case 'weekdays':
      return rule.days.includes(dow);
    case 'weekly':
      return rule.weekday === dow;
    case 'monthly':
      return d === rule.day_of_month;
    default:
      return false;
  }
}

function withDayContext(
  task: TaskDto,
  targetDate: string,
  completedSet: Set<string>,
): TaskDto {
  const completedOnDate = task.kind === 'daily' ? completedSet.has(task.id) : task.completed;
  const dueOnDate =
    task.kind === 'daily'
      ? isDueOnDate(task.recurrence, targetDate)
      : task.due_date === targetDate;
  return {
    ...task,
    completed_on_date: completedOnDate,
    due_on_date: dueOnDate,
  };
}

export function computeLocalCalendarMonth(
  year: number,
  month: number,
  tasks: TaskDto[],
  dailyCompletions: Record<string, string[]>,
): CalendarMonthResponse {
  const activeTasks = tasks.filter((t) => !t.archived);
  const totalDays = new Date(year, month, 0).getDate();
  const undated_todos = activeTasks.filter(
    (t) => t.kind === 'todo' && !t.due_date && !t.completed,
  );

  const days: CalendarDaySummaryDto[] = [];
  for (let d = 1; d <= totalDays; d++) {
    const iso = `${year}-${String(month).padStart(2, '0')}-${String(d).padStart(2, '0')}`;
    const completedSet = new Set(dailyCompletions[iso] ?? []);

    let todo_due_count = 0;
    let todo_completed_count = 0;
    let daily_due_count = 0;
    let daily_completed_count = 0;
    let urgent_or_important_count = 0;
    const tag_colors: string[] = [];

    for (const rawTask of activeTasks) {
      const dto = withDayContext(rawTask, iso, completedSet);
      if (!dto.due_on_date) continue;

      let isDone = false;
      if (dto.kind === 'daily') {
        daily_due_count += 1;
        if (dto.completed_on_date) {
          daily_completed_count += 1;
          isDone = true;
        }
      } else {
        if (dto.completed) {
          todo_completed_count += 1;
          isDone = true;
        } else {
          todo_due_count += 1;
        }
      }

      for (const tag of dto.tags) {
        const lower = tag.name.toLowerCase();
        if (!isDone && (lower === 'urgent' || lower === 'important')) {
          urgent_or_important_count += 1;
        }
        if (tag_colors.length < 4 && !tag_colors.includes(tag.color_hex)) {
          tag_colors.push(tag.color_hex);
        }
      }
    }

    days.push({
      date: iso,
      todo_due_count,
      todo_completed_count,
      daily_due_count,
      daily_completed_count,
      urgent_or_important_count,
      tag_colors,
    });
  }

  return { year, month, days, undated_todos };
}

export function computeLocalCalendarDay(
  date: string,
  tasks: TaskDto[],
  dailyCompletions: Record<string, string[]>,
): CalendarDayResponse {
  const activeTasks = tasks.filter((t) => !t.archived);
  const completedSet = new Set(dailyCompletions[date] ?? []);

  const todos_due: TaskDto[] = [];
  const dailies_due: TaskDto[] = [];
  const undated_todos: TaskDto[] = [];

  for (const rawTask of activeTasks) {
    const dto = withDayContext(rawTask, date, completedSet);
    if (dto.kind === 'daily') {
      if (dto.due_on_date) dailies_due.push(dto);
    } else if (dto.due_date === date) {
      todos_due.push(dto);
    } else if (!dto.due_date && !dto.completed) {
      undated_todos.push(dto);
    }
  }

  return {
    date,
    todos_due,
    dailies_due,
    undated_todos,
    habit_logs_count: 0,
  };
}

export function computeLocalUpcomingReminders(
  tasks: TaskDto[],
  leadDays: number,
  remindTags: string[],
  todayIso: string,
): UpcomingReminderDto[] {
  const wanted = new Set(remindTags.map((t) => t.trim().toLowerCase()).filter(Boolean));
  if (wanted.size === 0) return [];

  const [ty, tm, td] = todayIso.split('-').map(Number);
  const todayMs = new Date(ty, (tm || 1) - 1, td || 1).getTime();
  const out: UpcomingReminderDto[] = [];

  for (const task of tasks) {
    if (task.archived || task.kind !== 'todo' || task.completed || !task.due_date) {
      continue;
    }
    const matched = task.tags
      .map((t) => t.name)
      .filter((name) => wanted.has(name.trim().toLowerCase()));
    if (matched.length === 0) continue;

    const [dy, dm, dd] = task.due_date.split('-').map(Number);
    const dueMs = new Date(dy, (dm || 1) - 1, dd || 1).getTime();
    const daysUntil = Math.round((dueMs - todayMs) / 86400000);
    if (daysUntil < 0 || daysUntil > leadDays) continue;

    out.push({
      task_id: task.id,
      title: task.title,
      notes: task.notes,
      due_date: task.due_date,
      days_until_due: daysUntil,
      matched_tags: matched,
      trigger_key: `lead_${leadDays}_due_${task.due_date}`,
    });
  }

  out.sort((a, b) => a.days_until_due - b.days_until_due || a.title.localeCompare(b.title));
  return out;
}
