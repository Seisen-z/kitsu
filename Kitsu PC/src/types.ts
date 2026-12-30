// Mirrors the kitsu_core types that cross the Tauri boundary.

export type WatchStatus = "Watching" | "Planned" | "Completed" | "Dropped";
export const STATUSES: WatchStatus[] = ["Watching", "Planned", "Completed", "Dropped"];

export interface AnimeSummary {
  id: number;
  title: string;
  title_romaji: string | null;
  cover_url: string | null;
  cover_color: string | null;
  format: string | null;
  episodes: number | null;
  status: string | null;
  score: number | null;
  season: string | null;
  year: number | null;
  /** Only filled by Home, Schedule and Details queries. */
  banner_url: string | null;
  synopsis: string | null;
  genres: string[];
}

export interface DownloadItem {
  anime: AnimeSummary;
  episode: number;
  magnet: string;
  state: "starting" | "downloading" | "done" | "failed";
  /** 0 to 1. */
  progress: number;
  bytes: number;
  total: number;
  message: string | null;
}

export interface Airing {
  episode: number;
  airs_at: number;
}

export interface AiringItem {
  anime: AnimeSummary;
  airing: Airing;
}

export interface EpisodeInfo {
  number: number;
  title: string | null;
  duration_min: number | null;
  thumb_url: string | null;
  aired: boolean;
}

export interface ExternalLink {
  site: string;
  url: string;
}

export interface Related {
  relation: string;
  anime: AnimeSummary;
}

export interface AnimeDetails {
  summary: AnimeSummary;
  next_airing: Airing | null;
  episode_list: EpisodeInfo[];
  external_links: ExternalLink[];
  studios: string[];
  producers: string[];
  /** Movies and shows only, as are the fields down to `awards`. */
  cast: string[];
  directors: string[];
  writers: string[];
  networks: string[];
  country: string | null;
  awards: string | null;
  trailer_url: string | null;
  mal_id: number | null;
  /** ISO date, such as 2026-09-27. */
  start_date: string | null;
  relations: Related[];
  recommendations: AnimeSummary[];
}

export interface HomeFeed {
  spotlight: AnimeSummary[];
  popular: AnimeSummary[];
  trending: AnimeSummary[];
  top_rated: AnimeSummary[];
  movies: AnimeSummary[];
  upcoming: AnimeSummary[];
  this_season: AnimeSummary[];
  season_label: string;
  recently_updated: AnimeSummary[];
  latest_episodes: AiringItem[];
}

export interface CategoryShelf {
  id: string;
  title: string;
  kind: "genre" | "tag";
  value: string;
  items: AnimeSummary[];
}

export interface Span {
  start: number;
  end: number;
}

export interface SkipTimes {
  intro: Span | null;
  outro: Span | null;
}

export interface SubTrack {
  id: number;
  language: string;
  name: string;
}

export interface Cue {
  start: number;
  end: number;
  text: string;
  top: boolean;
}

export interface CuePage {
  cues: Cue[];
  done: boolean;
}

export type CinemaKind = "Movie" | "Series";
export type CinemaOrder = "Popular" | "TopRated" | "Newest";

export type Sort = "Popularity" | "Trending" | "Score" | "Title" | "Newest";

export interface WatchEntry {
  anime: AnimeSummary;
  status: WatchStatus;
  episodes_watched: number;
  updated_at: number;
}

export interface Progress {
  anime_id: number;
  episode: number;
  position_s: number;
  duration_s: number;
  finished: boolean;
  watched_at: number;
}

export interface ContinueItem {
  anime: AnimeSummary;
  episode: number;
  position_s: number;
  duration_s: number;
}

export interface Candidate {
  label: string;
  quality: string;
  size_bytes: number;
  seeders: number;
  magnet: string;
  subtitles: string[];
  /** "H.264" or "H.265" for movies and shows. Empty for anime. */
  codec: string;
}

export interface StreamHandle {
  url: string;
  resume_s: number;
  stream_id: string;
}

export interface ImportReport {
  watchlist: number;
  progress: number;
}

export type ErrorKind = "Network" | "RateLimited" | "NotFound" | "Storage" | "Invalid";

export interface CoreError {
  kind: ErrorKind;
  message: string;
}

export interface Filters {
  query: string;
  season: string | null;
  year: number | null;
  genre: string | null;
  tag?: string | null;
  status?: string | null;
  format: string | null;
  sort: Sort | null;
}

export interface TitlePage {
  items: AnimeSummary[];
  more: boolean;
}
