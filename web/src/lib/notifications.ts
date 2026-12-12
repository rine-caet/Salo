//! Native (Tauri Android/Desktop) + Web Notification delivery with local deduplication.

import { isNativeApp } from './api';
import type { UpcomingReminderDto } from './types';

const LS_NOTIFIED_KEYS = 'salo_notified_keys';

function getNotifiedSet(): Set<string> {
  try {
    const raw = localStorage.getItem(LS_NOTIFIED_KEYS);
    if (!raw) return new Set();
    return new Set(JSON.parse(raw) as string[]);
  } catch {
    return new Set();
  }
}

function saveNotifiedSet(set: Set<string>) {
  try {
    // Keep at most the most recent 200 keys so localStorage stays compact.
    const arr = Array.from(set).slice(-200);
    localStorage.setItem(LS_NOTIFIED_KEYS, JSON.stringify(arr));
  } catch {
    // ignore storage quota errors
  }
}

export async function requestLocalNotificationPermission(): Promise<boolean> {
  if (isNativeApp()) {
    try {
      const mod = await import('@tauri-apps/plugin-notification');
      let granted = await mod.isPermissionGranted();
      if (!granted) {
        const perm = await mod.requestPermission();
        granted = perm === 'granted';
      }
      return granted;
    } catch {
      return false;
    }
  }

  if (typeof window !== 'undefined' && 'Notification' in window) {
    if (Notification.permission === 'granted') return true;
    if (Notification.permission === 'denied') return false;
    try {
      const res = await Notification.requestPermission();
      return res === 'granted';
    } catch {
      return false;
    }
  }
  return false;
}

async function deliverLocalNotification(title: string, body: string): Promise<boolean> {
  if (isNativeApp()) {
    try {
      const mod = await import('@tauri-apps/plugin-notification');
      let granted = await mod.isPermissionGranted();
      if (!granted) {
        const perm = await mod.requestPermission();
        granted = perm === 'granted';
      }
      if (!granted) return false;
      mod.sendNotification({ title, body });
      return true;
    } catch {
      return false;
    }
  }

  if (
    typeof window !== 'undefined' &&
    'Notification' in window &&
    Notification.permission === 'granted'
  ) {
    new Notification(title, { body });
    return true;
  }
  return false;
}

export async function syncLocalQuestNotifications(
  reminders: UpcomingReminderDto[],
  enabled: boolean,
): Promise<number> {
  if (!enabled || reminders.length === 0) return 0;

  const sentSet = getNotifiedSet();
  const pending = reminders.filter((r) => !sentSet.has(`${r.task_id}:${r.trigger_key}`));
  if (pending.length === 0) return 0;

  const granted = await requestLocalNotificationPermission();
  if (!granted) return 0;

  let delivered = 0;
  for (const rem of pending) {
    const whenText =
      rem.days_until_due === 0
        ? 'due today'
        : rem.days_until_due === 1
          ? 'due tomorrow'
          : `due in ${rem.days_until_due} days`;
    const title = `Salo Quest Due: ${rem.title}`;
    const body = `${rem.title} is ${whenText} (${rem.due_date}) [${rem.matched_tags.join(', ')}]`;
    const ok = await deliverLocalNotification(title, body);
    if (ok) {
      sentSet.add(`${rem.task_id}:${rem.trigger_key}`);
      delivered += 1;
    }
  }

  if (delivered > 0) {
    saveNotifiedSet(sentSet);
  }
  return delivered;
}

export async function sendLocalTestNotification(): Promise<boolean> {
  const granted = await requestLocalNotificationPermission();
  if (!granted) return false;
  return deliverLocalNotification(
    'Salo Quests Reminder Test',
    'Local device notifications are active for your upcoming tagged deadlines.',
  );
}
