import { test } from 'node:test';
import assert from 'node:assert/strict';
import { DAY_TICK_MS, watchDay, type DayWatchEnv } from './dayWatch.ts';

/** A clock, a page visibility and timers the test moves by hand. */
function fakeEnv(start: string) {
  let day = start;
  let visible = true;
  let nextTimer = 0;
  const timers = new Map<number, () => void>();
  const listeners = new Map<string, Set<() => void>>();
  const env: DayWatchEnv = {
    today: () => day,
    visible: () => visible,
    every(ms, fn) {
      assert.equal(ms, DAY_TICK_MS);
      const id = ++nextTimer;
      timers.set(id, fn);
      return () => timers.delete(id);
    },
    on(event, fn) {
      const set = listeners.get(event) ?? new Set();
      set.add(fn);
      listeners.set(event, set);
      return () => set.delete(fn);
    },
  };
  return {
    env,
    setDay: (d: string) => (day = d),
    setVisible: (v: boolean) => (visible = v),
    tick: () => [...timers.values()].forEach((fn) => fn()),
    fire: (event: string) => [...(listeners.get(event) ?? [])].forEach((fn) => fn()),
    timerCount: () => timers.size,
    listenerCount: () => [...listeners.values()].reduce((n, s) => n + s.size, 0),
  };
}

test('overnight_resume_reports_the_new_day', () => {
  const f = fakeEnv('2026-12-16');
  const seen: [string, string][] = [];
  watchDay(f.env, '2026-12-16', (day, prev) => seen.push([day, prev]));

  // Hidden overnight: no ticking while hidden, and nothing reported yet.
  f.setVisible(false);
  f.fire('visibilitychange');
  assert.equal(f.timerCount(), 0);
  f.setDay('2026-12-17');
  assert.deepEqual(seen, []);

  // Back in the morning: the new day is reported once, and the tick runs again.
  f.setVisible(true);
  f.fire('visibilitychange');
  assert.deepEqual(seen, [['2026-12-17', '2026-12-16']]);
  assert.equal(f.timerCount(), 1);
  f.fire('focus');
  f.tick();
  assert.deepEqual(seen, [['2026-12-17', '2026-12-16']]);
});

test('minute_tick_catches_midnight_while_visible', () => {
  const f = fakeEnv('2026-12-16');
  const seen: string[] = [];
  watchDay(f.env, '2026-12-16', (day) => seen.push(day));
  f.tick();
  assert.deepEqual(seen, []);
  f.setDay('2026-12-17');
  f.tick();
  assert.deepEqual(seen, ['2026-12-17']);
});

test('focus_checks_the_day_and_stop_removes_everything', () => {
  const f = fakeEnv('2026-12-16');
  const seen: string[] = [];
  const stop = watchDay(f.env, '2026-12-16', (day) => seen.push(day));
  f.setDay('2026-12-17');
  f.fire('focus');
  assert.deepEqual(seen, ['2026-12-17']);
  stop();
  assert.equal(f.timerCount(), 0);
  assert.equal(f.listenerCount(), 0);
  f.setDay('2026-12-18');
  f.fire('focus');
  assert.deepEqual(seen, ['2026-12-17']);
});

test('a_stale_start_is_corrected_on_the_first_check', () => {
  // The module captured its day before the watcher started.
  const f = fakeEnv('2026-12-17');
  const seen: string[] = [];
  watchDay(f.env, '2026-12-16', (day) => seen.push(day));
  f.tick();
  assert.deepEqual(seen, ['2026-12-17']);
});
