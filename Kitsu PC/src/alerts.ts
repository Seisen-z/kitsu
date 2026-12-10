import { isPermissionGranted, requestPermission, sendNotification } from "@tauri-apps/plugin-notification";
import { useEffect } from "react";
import { api } from "./api";
import type { AiringItem } from "./types";

const SETTING = "notify_episodes";
const CHECK_EVERY_MS = 60_000;
const SCHEDULE_EVERY_MS = 30 * 60_000;

/** Asks the system for the right to show alerts. True when alerts can be shown. */
export async function allowAlerts(): Promise<boolean> {
  if (await isPermissionGranted()) return true;
  return (await requestPermission()) === "granted";
}

export function testAlert() {
  sendNotification({ title: "Kitsu", body: "Alerts are on. You will be told when a new episode is out." });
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
        for (const s of out) sendNotification({ title: s.anime.title, body: `Episode ${s.airing.episode} is out now` });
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
