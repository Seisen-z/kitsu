import { isPermissionGranted, requestPermission, sendNotification } from "@tauri-apps/plugin-notification";
import { useEffect, useSyncExternalStore } from "react";
import { api } from "./api";
import { startDownload } from "./downloads";
import type { AiringItem } from "./types";

export interface InAppAlert { id: number; title: string; body: string; animeId?: number; episode?: number }
const ALERT_EVENT = "kitsu-alert";
let alertId = 0;
let unreadCount = 0;
const countListeners = new Set<() => void>();
const emitCount = () => countListeners.forEach((l) => l());

export function clearAlertCount() {
  if (unreadCount === 0) return;
  unreadCount = 0;
  emitCount();
}

export function useAlertCount(): number {
  return useSyncExternalStore(
    (l) => {
      countListeners.add(l);
      return () => void countListeners.delete(l);
    },
    () => unreadCount,
  );
}

/** Tells the person in both places: a Windows notification, and a card inside the app. */
export function announce(title: string, body: string, animeId?: number, episode?: number) {
  unreadCount += 1;
  emitCount();
  sendNotification({ title, body });
  window.dispatchEvent(new CustomEvent<InAppAlert>(ALERT_EVENT, { detail: { id: ++alertId, title, body, animeId, episode } }));
}
export const onAlert = (fn: (a: InAppAlert) => void) => {
  const h = (e: Event) => fn((e as CustomEvent<InAppAlert>).detail);
  window.addEventListener(ALERT_EVENT, h);
  return () => window.removeEventListener(ALERT_EVENT, h);
};

const SETTING = "notify_episodes";
const CHECK_EVERY_MS = 60_000;
const SCHEDULE_EVERY_MS = 30 * 60_000;

/** Asks the system for the right to show alerts. True when alerts can be shown. */
export async function allowAlerts(): Promise<boolean> {
  if (await isPermissionGranted()) return true;
  return (await requestPermission()) === "granted";
}

export function testAlert() {
  announce("Kitsu", "Alerts are on. You will be told when a new episode is out.");
}

export const ALERTS_BLOCKED = "Alerts are blocked. Allow notifications in your system settings, and check that Do not disturb is off.";

/** Tells the user when an episode of a show on their Watching list comes out, while the app is open. */
export function useEpisodeAlerts() {
  useEffect(() => {
    let schedule: AiringItem[] = [];
    let fetched = 0;
    let last = Date.now();
    let live = true;

    const check = async () => {
      try {
        if ((await api.getSetting(SETTING)) !== "on") return;
        const now = Date.now();
        if (now - fetched > SCHEDULE_EVERY_MS) {
          schedule = await api.airingSchedule();
          fetched = now;
        }
        const watching = new Set((await api.watchlist("Watching")).map((e) => e.anime.id));
        const out = schedule.filter((s) => watching.has(s.anime.id) && s.airing.airs_at * 1000 <= now && s.airing.airs_at * 1000 > last);
        last = now;
        if (!live) return;
        const auto = (await api.getSetting("auto_download")) === "on";
        const saved = auto ? new Set((await api.downloadList()).map((d) => d.anime.id)) : new Set<number>();
        for (const s of out) {
          const grab = auto && saved.has(s.anime.id);
          announce(s.anime.title, `Episode ${s.airing.episode} is out now${grab ? ". Saving it to this PC" : ""}`, s.anime.id, s.airing.episode);
          if (grab) void startDownload(s.anime, s.airing.episode);
        }
      } catch { /* try again at the next check */ }
    };

    const timer = setInterval(check, CHECK_EVERY_MS);
    void check();
    return () => {
      live = false;
      clearInterval(timer);
    };
  }, []);
}
