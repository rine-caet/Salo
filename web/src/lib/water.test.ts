import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  BOTTLE_ML,
  CUP_ML,
  createWaterLog,
  entryTime,
  glassesToGo,
  litres,
  MAX_ENTRY_ML,
  totalMl,
  validEntryMl,
  waterProgressText,
} from './water.ts';

test('sizes', () => {
  assert.equal(CUP_ML, 150);
  assert.equal(BOTTLE_ML, 500);
  assert.equal(MAX_ENTRY_ML, 2000);
  assert.equal(totalMl([{ ml: 250 }, { ml: 500 }]), 750);
  assert.equal(totalMl([]), 0);
});

test('litres formats', () => {
  assert.equal(litres(1250), '1.25');
  assert.equal(litres(2000), '2');
  assert.equal(litres(500), '0.5');
  assert.equal(litres(0), '0');
  assert.equal(litres(333), '0.33');
});

test('glasses to go', () => {
  assert.equal(glassesToGo(1250, 2000, 250), 3);
  assert.equal(glassesToGo(2100, 2000, 250), 0);
  assert.equal(glassesToGo(1900, 2000, 250), 1);
});

test('progress text', () => {
  assert.equal(waterProgressText(1750, 2000, 250), '1 more glass to go');
  assert.equal(waterProgressText(1000, 2000, 250), '4 more glasses to go');
  assert.equal(waterProgressText(2000, 2000, 250), 'Goal reached today');
  assert.equal(waterProgressText(2600, 2000, 250), 'Goal reached today');
});

test('entry bounds', () => {
  assert.equal(validEntryMl(0), false);
  assert.equal(validEntryMl(1), true);
  assert.equal(validEntryMl(2000), true);
  assert.equal(validEntryMl(2001), false);
  assert.equal(validEntryMl(1.5), false);
  assert.equal(validEntryMl(Number.NaN), false);
});

function fakeLog() {
  const ops: { op: string; payload: Record<string, unknown> }[] = [];
  let n = 0;
  const log = createWaterLog({
    enqueue: (op, payload) => {
      ops.push({ op, payload });
    },
    newId: () => `u${++n}`,
    now: () => '2026-12-18T08:00:00.000Z',
  });
  return { log, ops };
}

test('water totals are kept per date', () => {
  const { log, ops } = fakeLog();
  log.add(250, '2026-12-18');
  log.add(500, '2026-12-19');
  log.add(250, '2026-12-18');
  assert.equal(log.totalFor('2026-12-18'), 500);
  assert.equal(log.totalFor('2026-12-19'), 500);
  assert.equal(log.totalFor('2026-12-20'), 0);
  assert.deepEqual(ops[1], {
    op: 'add_water',
    payload: { client_uuid: 'u2', date: '2026-12-19', ml: 500, created_at: '2026-12-18T08:00:00.000Z' },
  });
  // Newest first.
  assert.deepEqual(log.entriesFor('2026-12-18').map((e) => e.client_uuid), ['u3', 'u1']);
});

test('undo before sync leaves one entry', () => {
  const { log, ops } = fakeLog();
  const day = '2026-12-18';
  const first = log.add(250, day);
  assert.equal(log.totalFor(day), 250);
  log.remove(first, day);
  assert.equal(log.totalFor(day), 0);
  log.remove(first, day); // a second Undo tap changes nothing
  assert.ok(log.totalFor(day) >= 0);
  log.add(300, day);
  assert.deepEqual(
    ops.map((o) => o.op),
    ['add_water', 'delete_water', 'add_water'],
  );
  assert.deepEqual(ops[1].payload, { id: first });
  assert.equal(log.totalFor(day), 300);
  assert.equal(log.entriesFor(day).length, 1);
});

test('add refuses amounts the server would refuse', () => {
  const { log, ops } = fakeLog();
  assert.throws(() => log.add(0, '2026-12-18'));
  assert.throws(() => log.add(2001, '2026-12-18'));
  assert.equal(ops.length, 0);
});

test('a server copy replaces the day', () => {
  const { log } = fakeLog();
  log.add(250, '2026-12-18');
  log.setDay('2026-12-18', [
    { id: 's1', client_uuid: 'u1', date: '2026-12-18', ml: 250, created_at: '2026-12-18T07:00:00Z' },
    { id: 's2', client_uuid: null, date: '2026-12-18', ml: 400, created_at: '2026-12-18T09:00:00Z' },
  ]);
  assert.equal(log.totalFor('2026-12-18'), 650);
  assert.deepEqual(log.entriesFor('2026-12-18').map((e) => e.id), ['s2', 's1']);
});

test('a hidden entry is left out until undone or removed', () => {
  const { log, ops } = fakeLog();
  const day = '2026-12-18';
  const a = log.add(250, day);
  log.add(500, day);
  log.hide(a, day);
  assert.equal(log.totalFor(day), 500);
  assert.equal(log.entriesFor(day).length, 1);
  log.unhide(a, day);
  assert.equal(log.totalFor(day), 750);
  log.hide(a, day);
  log.remove(a, day);
  assert.equal(log.totalFor(day), 500);
  assert.deepEqual(ops.map((o) => o.op), ['add_water', 'add_water', 'delete_water']);
});

test('a hidden entry stays hidden when the server copy arrives', () => {
  const { log } = fakeLog();
  const day = '2026-12-18';
  const a = log.add(250, day);
  log.hide(a, day);
  log.setDay(day, [{ id: 's1', client_uuid: a, date: day, ml: 250, created_at: '2026-12-18T08:00:00Z' }]);
  assert.equal(log.totalFor(day), 0);
  log.unhide('s1', day);
  assert.equal(log.totalFor(day), 250);
});

test('entry time is the local clock', () => {
  assert.equal(entryTime(new Date(2026, 11, 18, 8, 5).toISOString()), '08:05');
  assert.equal(entryTime(new Date(2026, 11, 18, 21, 40).toISOString()), '21:40');
  assert.equal(entryTime('not a time'), '');
});

test('an added glass carries the time it was logged, for a later sync', () => {
  const { log, ops } = fakeLog();
  log.add(250, '2026-12-18');
  const entry = log.entriesFor('2026-12-18')[0];
  assert.equal((ops[0].payload as { created_at?: string }).created_at, entry.created_at);
  assert.ok(entry.created_at);
});
