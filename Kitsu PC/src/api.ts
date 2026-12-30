// Every call goes to the Rust core. No logic lives here.
import { invoke } from "@tauri-apps/api/core";
import type {
  AiringItem, AnimeDetails, AnimeSummary, Candidate, CategoryShelf, ContinueItem, CoreError, Filters,
  CinemaKind, DownloadItem, CinemaOrder, HomeFeed, ImportReport, Progress, SkipTimes, SubTrack, CuePage, StreamHandle, TitlePage, WatchEntry, WatchStatus,
} from "./types";

const CATALOG_TTL_MS = 10 * 60 * 1000;
const catalogCache = new Map<string, { at: number; rows: Promise<AnimeSummary[]> }>();
const memoCache = new Map<string, { at: number; value: Promise<unknown> }>();

/** Remembers a read for a few minutes, so going back to a screen shows it at once with no reload. Failures are not kept. */
function memo<T>(key: string, load: () => Promise<T>, ttl = CATALOG_TTL_MS): Promise<T> {
  const hit = memoCache.get(key);
  if (hit && Date.now() - hit.at < ttl) return hit.value as Promise<T>;
  const value = load();
  memoCache.set(key, { at: Date.now(), value });
  value.catch(() => memoCache.delete(key));
  if (memoCache.size > 400) memoCache.delete(memoCache.keys().next().value!);
  return value;
}

let imageBase: string | null = null;

/** Asks the core where pictures are cached. Call once before the first screen draws. */
export async function loadImageBase(): Promise<void> {
  try { imageBase = await invoke<string>("image_base"); } catch { imageBase = null; }
}

/** A picture address that goes through the core's disk cache: fetched once, then instant and offline-safe. */
export function cached(url: string | null | undefined): string | null | undefined {
  if (!url || !imageBase || !/^https?:/i.test(url)) return url;
  return `${imageBase}?u=${encodeURIComponent(url)}`;
}

export const api = {
  search: (f: Filters, page: number) =>
    memo(`search:${JSON.stringify([f, page])}`, () =>
      invoke<AnimeSummary[]>("search", {
        query: f.query,
        season: f.season,
        year: f.year,
        genre: f.genre,
        tag: f.tag ?? null,
        status: f.status ?? null,
        format: f.format,
        sort: f.sort,
        page,
      }),
    ),
  cinemaCatalog: (kind: CinemaKind, order: CinemaOrder, genre: string | null, search: string | null, page: number) => {
    // Pages are remembered for a few minutes, so coming back to a screen is instant.
    const key = JSON.stringify([kind, order, genre, search, page]);
    const hit = catalogCache.get(key);
    if (hit && Date.now() - hit.at < CATALOG_TTL_MS) return hit.rows;
    const rows = invoke<AnimeSummary[]>("cinema_catalog", { kind, order, genre, search, page });
    catalogCache.set(key, { at: Date.now(), rows });
    rows.catch(() => catalogCache.delete(key));
    return rows;
  },
  creditTitles: (id: number, name: string, page: number) => memo(`credit:${id}:${name}:${page}`, () => invoke<TitlePage>("credit_titles", { id, name, page })),
  popular: (page: number) => memo(`popular:${page}`, () => invoke<AnimeSummary[]>("popular", { page })),
  airingThisWeek: (page: number) => memo(`airweek:${page}`, () => invoke<AiringItem[]>("airing_this_week", { page })),
  homeFeed: () => memo("home", () => invoke<HomeFeed>("home_feed")),
  animeCategories: () => memo("anime_categories", () => invoke<CategoryShelf[]>("anime_categories")),
  latestEpisodes: (page: number) => memo(`latest:${page}`, () => invoke<AiringItem[]>("latest_episodes", { page })),
  randomAnime: () => invoke<AnimeSummary>("random_anime"),
  airingSchedule: () => memo("schedule", () => invoke<AiringItem[]>("airing_schedule")),
  seasons: (id: number) => memo(`seasons:${id}`, () => invoke<AnimeSummary[]>("anime_seasons", { id })),
  details: (id: number) => memo(`details:${id}`, () => invoke<AnimeDetails>("anime_details", { id })),
  fileSkipTimes: (streamId: string) => invoke<SkipTimes>("file_skip_times", { streamId }),
  skipTimes: (malId: number, episode: number, length = 0) => invoke<SkipTimes>("skip_times", { malId, episode, length }),
  subtitleFocus: (streamId: string, seconds: number) => invoke<void>("subtitle_focus", { streamId, seconds }),
  subtitleTracks: (streamId: string) => invoke<SubTrack[]>("subtitle_tracks", { streamId }),
  subtitleUrls: (streamId: string, includeFallback = false) =>
    invoke<{ label: string; language: string; url: string; referer: string }[]>("subtitle_urls", { streamId, includeFallback }),
  downloadStart: (anime: AnimeSummary, episode: number, magnet: string) => invoke<void>("download_start", { anime, episode, magnet }),
  downloadFolder: () => invoke<string>("download_folder"),
  setDownloadFolder: (path: string) => invoke<string>("set_download_folder", { path }),
  downloadQualities: (input: string) => invoke<number[]>("download_qualities", { input }),
  downloadList: () => invoke<DownloadItem[]>("download_list"),
  downloadRemove: (animeId: number, episode: number) => invoke<void>("download_remove", { animeId, episode }),
  imageBase: () => invoke<string>("image_base"),
  streamReady: (streamId: string) => invoke<number | null>("stream_ready", { streamId }),
  storageBytes: () => invoke<number>("storage_bytes"),
  clearStorage: () => invoke<number>("clear_storage"),
  setPresence: (title: string, episode: string, image: string | null, startedAt: number | null) => invoke<void>("set_presence", { title, episode, image, startedAt }),
  clearPresence: () => invoke<void>("clear_presence"),
  subtitleCues: (streamId: string, track: number, from: number) => invoke<CuePage>("subtitle_cues", { streamId, track, from }),
  continueList: (limit: number, scope: "anime" | "movies" | "shows") => invoke<ContinueItem[]>("continue_list", { limit, scope }),
  startWatching: (anime: AnimeSummary) => invoke<void>("start_watching", { anime }),
  watchlist: (status: WatchStatus) => invoke<WatchEntry[]>("watchlist", { status }),
  watchEntry: (id: number) => invoke<WatchEntry | null>("watch_entry", { id }),
  setStatus: (anime: AnimeSummary, status: WatchStatus) => invoke<void>("set_status", { anime, status }),
  removeFromList: (id: number) => invoke<void>("remove_from_list", { id }),
  episodeProgress: (id: number) => invoke<Progress[]>("episode_progress", { id }),
  releases: (anime: AnimeSummary, episode: number) => invoke<Candidate[]>("releases", { anime, episode }),
  openStream: (animeId: number, episode: number, input: string) =>
    invoke<StreamHandle>("open_stream", { animeId, episode, input }),
  closeStream: (streamId: string) => invoke<void>("close_stream", { streamId }),
  saveProgress: (animeId: number, episode: number, positionS: number, durationS: number) =>
    invoke<Progress>("save_progress", { animeId, episode, positionS, durationS }),
  finishEpisode: (animeId: number, episode: number) => invoke<void>("finish_episode", { animeId, episode }),
  nextEpisode: (episode: number, total: number | null) => invoke<number | null>("next_episode", { episode, total }),
  getSetting: (key: string) => invoke<string | null>("get_setting", { key }),
  setSetting: (key: string, value: string) => invoke<void>("set_setting", { key, value }),
  exportHistory: (path: string) => invoke<void>("export_history", { path }),
  importHistory: (path: string) => invoke<ImportReport>("import_history", { path }),
};

/** Tauri sends a CoreError object. Anything else is wrapped so screens always get one shape. */
export function toCoreError(e: unknown): CoreError {
  if (e && typeof e === "object" && "message" in e && "kind" in e) {
    const c = e as CoreError;
    return { kind: c.kind, message: plainMessage(c.kind, c.message) };
  }
  return { kind: "Network", message: plainMessage("Network", typeof e === "string" ? e : e instanceof Error ? e.message : "") };
}

// Words that only make sense to a developer: request failures, addresses, status codes, parser complaints.
const TECHNICAL = /error sending|https?:|url|os error|tcp|dns|tls|certificate|timed out|timeout|connect|status \d|reqwest|hyper|json|expected |unexpected|panick|exception|\bat \w+::|\{|\}|unreadable|sent something/i;

/** What the person sees: a short sentence about what happened and what to do, never the cause inside the program. */
function plainMessage(kind: string, message: string): string {
  if (/^Could not reach the (link|video)/i.test(message)) return "This video isn't available right now. Try again, or pick another source.";
  if (kind === "RateLimited") return "Too many requests right now. Wait a moment and try again.";
  if (!message || TECHNICAL.test(message) || /^Could not reach/i.test(message)) {
    return kind === "Network" ? "Can't connect right now. Check your internet and try again." : "Something went wrong. Please try again.";
  }
  return message;
}
