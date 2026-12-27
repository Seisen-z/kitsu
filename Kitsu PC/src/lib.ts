import type { AnimeSummary, Candidate, Progress } from "./types";

/** A soft, blurry-looking stand-in in the cover's own colour, or plain dark grey when it is not known. */
function softShade(color: string | null | undefined): string {
  const tone = color ? `color-mix(in oklch, ${color} 45%, oklch(0.2 0 0))` : "oklch(0.27 0 0)";
  return `radial-gradient(120% 90% at 50% 35%, ${tone} 0%, oklch(0.18 0 0) 100%)`;
}

/** What shows behind a picture before it arrives. */
export function posterGradient(anime: Partial<Pick<AnimeSummary, "cover_color">>): string {
  return softShade(anime.cover_color);
}

export function heroGradient(color: string | null): string {
  return softShade(color);
}

export function clock(seconds: number): string {
  const s = Math.max(0, Math.floor(seconds));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const sec = String(s % 60).padStart(2, "0");
  return h > 0 ? `${h}:${String(m).padStart(2, "0")}:${sec}` : `${m}:${sec}`;
}

export function fraction(p: Pick<Progress, "position_s" | "duration_s" | "finished"> | undefined): number {
  if (!p) return 0;
  if (p.finished) return 1;
  return p.duration_s > 0 ? Math.min(1, p.position_s / p.duration_s) : 0;
}

export function sizeLabel(bytes: number): string {
  const gb = bytes / 1024 ** 3;
  return gb >= 1 ? `${gb.toFixed(1)} GB` : `${Math.round(bytes / 1024 ** 2)} MB`;
}

export function metaLine(a: AnimeSummary): string {
  const status = a.status ? a.status.charAt(0) + a.status.slice(1).toLowerCase().replace(/_/g, " ") : null;
  return [a.format, a.episodes ? `${a.episodes} episodes` : null, status].filter(Boolean).join(" · ");
}

export function airingLabel(airsAt: number): string {
  return new Date(airsAt * 1000).toLocaleDateString(undefined, { weekday: "short", hour: "numeric", minute: "2-digit" });
}

const FORMAT_LABELS: Record<string, string> = { TV_SHORT: "TV Short", MOVIE: "Movie", SPECIAL: "Special" };

export function formatLabel(format: string | null): string | null {
  return format ? (FORMAT_LABELS[format] ?? format) : null;
}

/** "SEQUEL" gives "Sequel". */
export function titleCase(s: string): string {
  return s.charAt(0) + s.slice(1).toLowerCase().replace(/_/g, " ");
}

/** "2026-09-27" gives "September 27, 2026". A bare year stays a year. */
export function dateLabel(iso: string | null): string | null {
  if (!iso) return null;
  const [y, m, d] = iso.split("-").map(Number);
  if (!m || !d) return String(y);
  return new Date(y, m - 1, d).toLocaleDateString(undefined, { year: "numeric", month: "long", day: "numeric" });
}

/** Time left until `unixSeconds`, such as "3d 14h" or "16h 6m". */
export function countdown(unixSeconds: number, now = Date.now() / 1000): string {
  const s = Math.max(0, Math.floor(unixSeconds - now));
  const d = Math.floor(s / 86400);
  const h = Math.floor((s % 86400) / 3600);
  const m = Math.floor((s % 3600) / 60);
  if (d > 0) return `${d}d ${h}h`;
  if (h > 0) return `${h}h ${m}m`;
  return `${m}m`;
}

export function clockTime(unixSeconds: number): string {
  return new Date(unixSeconds * 1000).toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit", hour12: false });
}

/** Numbers releases within each quality: 1080p Mirror 1, 1080p Mirror 2, and so on. */
export function mirrors(list: Candidate[]): { release: Candidate; mirror: number }[] {
  const count = new Map<string, number>();
  return list.map((release) => {
    const mirror = (count.get(release.quality) ?? 0) + 1;
    count.set(release.quality, mirror);
    return { release, mirror };
  });
}


/** Ids from the movie and TV catalog start here. Anime ids are far lower. */
const CINEMA_BASE = 2_000_000_000;

export const isCinema = (anime: Pick<AnimeSummary, "id">): boolean => anime.id >= CINEMA_BASE;

/** "Episode 5" for anime. Series show "S2 E5" and movies "Movie". */
export function episodeName(anime: Pick<AnimeSummary, "id" | "format">, n: number): string {
  if (!isCinema(anime)) return `Episode ${n}`;
  if (anime.format === "MOVIE") return "Movie";
  return `S${Math.floor(n / 1000)} E${n % 1000}`;
}

/** A shorter form for tight spaces: "Ep 5", "S2 E5" or "Movie". */
export function episodeShort(anime: Pick<AnimeSummary, "id" | "format">, n: number): string {
  return isCinema(anime) ? episodeName(anime, n) : `Ep ${n}`;
}


const QUALITY_ORDER = ["1080p", "720p", "2160p", "480p", "360p"];

/**
 * The order "Auto" tries movie and TV releases in: 1080p first, then 720p, then 4K. Inside a quality, files the
 * built-in player can decode (MP4, H.264, plain stereo/5.1 sound) come before HEVC, remux, HDR, Dolby Vision and DTS.
 */
export function autoOrder(list: Candidate[]): Candidate[] {
  const hard = /hevc|x265|h\.?265|\bav1\b|truehd|remux|\bdv\b|dolby vision|hdr|10.?bit|dts/i;
  const score = (c: Candidate) => {
    const q = QUALITY_ORDER.indexOf(c.quality);
    return (q === -1 ? QUALITY_ORDER.length : q) * 10 + (hard.test(c.label) ? 5 : 0) + (/mp4/i.test(c.label) ? -2 : 0);
  };
  return list.map((c, i) => ({ c, i })).sort((a, b) => score(a.c) - score(b.c) || a.i - b.i).map((x) => x.c);
}

/** Movies and TV the viewer left on Auto, and the releases Auto has already tried and failed. */
export const autoState = { key: "", failed: new Set<string>(), manual: false };

/** True while a movie or episode is on Auto: it has not been picked by hand. */
export const isAuto = (anime: { id: number }, episode: number): boolean => autoState.key === `${anime.id}:${episode}` && !autoState.manual;
