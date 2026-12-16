// "Rest over" when the rest timer ends while Salo is in the background (spec 8.2). Never throws
// and never asks for permission: it uses the one the app already has for reminders.
//
// Android schedules a silent notification with vibration through the notification plugin. The
// plugin ignores `schedule` on desktop and would show it at once, so the desktop app takes the
// web path, where the plugin stands in for the browser's `Notification`.
import { isNativeApp } from './api';

const REST_ID = 7301;
const CHANNEL_ID = 'salo-rest';

let channel: Promise<void> | null = null;
let webTimer: ReturnType<typeof setTimeout> | null = null;
/** Calls run in order, so a quick Skip cannot finish before the schedule it cancels. */
let chain: Promise<void> = Promise.resolve();

function serial(task: () => Promise<void>): Promise<void> {
  chain = chain.then(task).catch(() => {
    // No notification: the on-screen "Ready" is enough.
  });
  return chain;
}

function isMobileNative(): boolean {
  return (
    isNativeApp() &&
    typeof navigator !== 'undefined' &&
    /android|iphone|ipad|ipod/i.test(navigator.userAgent)
  );
}

function bodyFor(nextName: string | null): string {
  return nextName ? `next: ${nextName}` : 'Ready for the next set';
}

function clearWebTimer() {
  if (webTimer !== null) clearTimeout(webTimer);
  webTimer = null;
}

async function plugin() {
  return import('@tauri-apps/plugin-notification');
}

export function scheduleRestNotification(endAt: number, nextName: string | null): Promise<void> {
  return serial(async () => {
    clearWebTimer();
    const body = bodyFor(nextName);
    if (isMobileNative()) {
      const mod = await plugin();
      await mod.cancel([REST_ID]);
      if (!(await mod.isPermissionGranted())) return;
      channel ??= mod
        .createChannel({
          id: CHANNEL_ID,
          name: 'Rest timer',
          vibration: true,
          importance: mod.Importance.Default,
        })
        .catch((err: unknown) => {
          channel = null;
          throw err;
        });
      await channel;
      mod.sendNotification({
        id: REST_ID,
        channelId: CHANNEL_ID,
        title: 'Rest over',
        body,
        schedule: mod.Schedule.at(new Date(endAt), false, true),
        silent: true,
      });
      return;
    }
    if (typeof window === 'undefined' || !('Notification' in window)) return;
    webTimer = setTimeout(
      () => {
        webTimer = null;
        try {
          if (Notification.permission === 'granted' && document.visibilityState === 'hidden') {
            new Notification('Rest over', { body });
          }
        } catch {
          // No notification: the on-screen "Ready" is enough.
        }
      },
      Math.max(0, endAt - Date.now()),
    );
  });
}

export function cancelRestNotification(): Promise<void> {
  return serial(async () => {
    clearWebTimer();
    if (isMobileNative()) await (await plugin()).cancel([REST_ID]);
  });
}
