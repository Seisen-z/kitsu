import { useEffect, useSyncExternalStore } from "react";
import { api, toCoreError } from "./api";
import { autoOrder, isCinema } from "./lib";
import type { AnimeSummary, DownloadItem } from "./types";

// One list of downloads for the whole app, refreshed every second while anything is running.
let items: DownloadItem[] = [];
let pending = new Set<string>();
const listeners = new Set<() => void>();
let timer = 0;
let busy = false;

/** Download speed per episode, worked out from how many bytes arrived between refreshes. */
const speedLog = new Map<string, { values: number[]; peak: number; last: number; at: number; speed: number }>();
export function speedOf(animeId: number, episode: number) {
  return speedLog.get(downloadKey(animeId, episode)) ?? { values: [] as number[], peak: 0, last: 0, at: 0, speed: 0 };
}
function sample(list: DownloadItem[]) {
  const now = Date.now();
  for (const d of list) {
    const key = downloadKey(d.anime.id, d.episode);
    const log = speedLog.get(key) ?? { values: [], peak: 0, last: d.bytes, at: now, speed: 0 };
    const seconds = Math.max(0.5, (now - log.at) / 1000);
    log.speed = d.state === "downloading" ? Math.max(0, (d.bytes - log.last) / seconds) : 0;
    log.last = d.bytes;
    log.at = now;
    log.values.push(log.speed);
    if (log.values.length > 100) log.values.shift();
    log.peak = Math.max(log.peak, log.speed);
    speedLog.set(key, log);
  }
}

const emit = () => listeners.forEach((l) => l());
export const downloadKey = (animeId: number, episode: number) => `${animeId}:${episode}`;

export async function refreshDownloads() {
  if (busy) return;
  busy = true;
  try {
    const next = await api.downloadList();
    sample(next);
    items = next;
    emit();
  } catch { /* keep the last list */ } finally {
    busy = false;
  }
  const running = items.some((d) => d.state === "starting" || d.state === "downloading");
  if (running && !timer) timer = window.setInterval(() => void refreshDownloads(), 1000);
  else if (!running && timer) {
    clearInterval(timer);
    timer = 0;
  }
}

/** The downloads, and which episodes are being set up. Loads the list the first time it is used. */
export function useDownloads() {
  useEffect(() => { void refreshDownloads(); }, []);
  const subscribe = (l: () => void) => { listeners.add(l); return () => void listeners.delete(l); };
  const list = useSyncExternalStore(subscribe, () => items);
  const wait = useSyncExternalStore(subscribe, () => pending);
  return {
    items: list,
    find: (animeId: number, episode: number) => list.find((d) => d.anime.id === animeId && d.episode === episode),
    isPending: (animeId: number, episode: number) => wait.has(downloadKey(animeId, episode)),
  };
}

/** Looks up the best source and saves the episode. Returns a short message about what happened. */
export async function startDownload(anime: AnimeSummary, episode: number, chosen?: string): Promise<{ ok: boolean; message: string }> {
  const key = downloadKey(anime.id, episode);
  if (pending.has(key)) return { ok: true, message: "Already starting" };
  pending = new Set(pending).add(key);
  emit();
  try {
    let magnet = chosen;
    if (!magnet) {
      const found = await api.releases(anime, episode);
      const list = isCinema(anime) ? autoOrder(found) : found;
      if (list.length === 0) return { ok: false, message: "No source has this episode yet." };
      magnet = list[0].magnet;
    }
    await api.downloadStart(anime, episode, magnet);
    await refreshDownloads();
    return { ok: true, message: "Downloading" };
  } catch (e) {
    return { ok: false, message: toCoreError(e).message };
  } finally {
    pending = new Set(pending);
    pending.delete(key);
    emit();
  }
}

export async function removeDownload(animeId: number, episode: number) {
  await api.downloadRemove(animeId, episode).catch(() => {});
  await refreshDownloads();
}
