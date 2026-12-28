import { BlurImg } from "../components/BlurImg";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { command, destroy, getProperty, init, listenEvents, observeProperties, setProperty, type MpvObservableProperty } from "tauri-plugin-libmpv-api";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { api, toCoreError } from "../api";
import { Icon } from "../components/Icon";
import { LogoLoader } from "../components/LogoLoader";
import { Choice, ControlButton, Popover, PopoverTitle, Row, Slider, Switch } from "../components/player/parts";
import { Button } from "../components/ui";
import { byCodec, getCodec } from "../codec";
import { useAsync } from "../hooks";
import { autoOrder, autoState, clock, episodeName, episodeShort, isAuto, isCinema, posterGradient } from "../lib";
import { savedMirror, saveMirror } from "../mirror";
import { useNav } from "../nav";
import type { AnimeSummary, Candidate, CoreError, SkipTimes, StreamHandle } from "../types";
import { usePlayerPrefs, type Fit, type SubSize, type SubStyle } from "./playerPrefs";

const SPEEDS = [0.5, 0.75, 1, 1.25, 1.5, 2];
const SAVE_EVERY_MS = 5000;
const HIDE_AFTER_MS = 3000;

const SHORTCUTS: [string, string][] = [
  ["Play or pause", "Space"], ["Back 10 seconds", "←"], ["Forward 10 seconds", "→"], ["Volume up", "↑"],
  ["Volume down", "↓"], ["Mute", "M"], ["Full screen", "F"], ["Video stats", "D"], ["Screenshot", "S"],
  ["Subtitle earlier", "Z"], ["Subtitle later", "X"], ["Leave player", "Esc"],
];

const OBSERVED_PROPERTIES = [
  ["pause", "flag"],
  ["time-pos", "double", "none"],
  ["duration", "double", "none"],
  ["demuxer-cache-time", "double", "none"],
  ["volume", "double", "none"],
  ["mute", "flag"],
  ["speed", "double", "none"],
  ["aid", "node", "none"],
  ["sid", "node", "none"],
  ["vid", "node", "none"],
  ["sub-visibility", "flag"],
  ["eof-reached", "flag"],
  ["track-list", "node", "none"],
  ["video-params/w", "int64", "none"],
  ["video-params/h", "int64", "none"],
] as const satisfies MpvObservableProperty[];

// Starting and stopping mpv run one after another, so a slow shutdown can never hit the next player.
let mpvQueue: Promise<unknown> = Promise.resolve();
function queued<T>(job: () => Promise<T>): Promise<T> {
  const run = mpvQueue.then(job);
  mpvQueue = run.catch(() => {});
  return run;
}
const stopMpv = () => void queued(destroy).catch(() => {});

type Menu = "episodes" | "audio" | "settings" | "more" | null;
type Sub = "speed" | "quality" | "subs" | "keys" | null;

interface MpvTrack {
  id: number;
  type: "video" | "audio" | "sub";
  lang?: string;
  title?: string;
  selected?: boolean;
  "demux-w"?: number;
  "demux-h"?: number;
  "demux-channel-count"?: number;
}

interface Props {
  anime: AnimeSummary;
  episode: number;
  input: string;
}

const SUB_SCALE: Record<SubSize, number> = { small: 0.75, medium: 1.0, large: 1.3 };

const LANGUAGES: Record<string, string[]> = {
  en: ["eng", "english"], ja: ["jpn", "japanese"], ko: ["kor", "korean"], zh: ["chi", "zho", "zht", "zhe", "zhc", "chinese"],
  hi: ["hin", "hindi"], es: ["spa", "spl", "spanish"], fr: ["fre", "fra", "french"], de: ["ger", "deu", "german"],
  it: ["ita", "italian"], pt: ["por", "pob", "portuguese"], ru: ["rus", "russian"], ar: ["ara", "arabic"], tr: ["tur", "turkish"],
  th: ["tha", "thai"], vi: ["vie", "vietnamese"], id: ["ind", "indonesian"], ta: ["tam", "tamil"], te: ["tel", "telugu"],
  pl: ["pol", "polish"], nl: ["dut", "nld", "dutch"], ms: ["may", "msa", "malay"],
};

/** One short code for a language, however the video writes it: "jpn", "ja-JP" and "Japanese" are all "ja". */
function langCode(raw?: string | null): string {
  const l = (raw ?? "").trim().toLowerCase().split(/[-_\s]/)[0];
  const hit = Object.entries(LANGUAGES).find(([code, names]) => code === l || names.includes(l));
  return hit ? hit[0] : l === "und" ? "" : l;
}

/** Full tracks first, then those for the hard of hearing. Signs, songs, forced lines and commentary come last. */
function trackRank(title?: string): number {
  const t = (title ?? "").toLowerCase();
  if (/forced|\bsigns?\b|\bsongs?\b|comment|descri/.test(t)) return 2;
  return /\bsdh\b|\bcc\b|hearing/.test(t) ? 1 : 0;
}

/** The best track in a language. Earlier ones win when they are equally good. */
function bestInLanguage<T extends { lang?: string; title?: string }>(list: T[], language: string): T | undefined {
  const named = (LANGUAGES[language] ?? []).filter((n) => n.length > 3);
  const same = list.filter((t) => {
    const own = langCode(t.lang);
    return own ? own === language : named.some((n) => (t.title ?? "").toLowerCase().includes(n));
  });
  return same.sort((a, b) => trackRank(a.title) - trackRank(b.title))[0];
}

/** The languages to play a title's sound in, best first. Japanese and Korean titles keep their own sound (with
 *  English subtitles), and so does all anime. Everything else plays in English when it can. */
function soundOrder(origin: string | undefined, anime: boolean): string[] {
  if (anime) return ["ja", "ko", "zh", "en"];
  return origin === "ja" || origin === "ko" ? [origin, "en"] : origin ? ["en", origin] : ["en"];
}

/** True when a Japanese or Korean title came with dubbed sound only. Tracks that do not say their language may be
 *  the original, so they count as it. */
function dubbedOnly(sounds: { lang?: string; title?: string }[], origin: string | undefined): boolean {
  if (origin !== "ja" && origin !== "ko" || sounds.length === 0) return false;
  return sounds.every((t) => langCode(t.lang)) && !bestInLanguage(sounds, origin);
}

const isKissKH = (label: string) => /kisskh/i.test(label);

/** Whether a release may have sound in this language, going by what its label says. */
function mayHaveSound(label: string, language: string): boolean {
  // KissKH sometimes lists a different show under the same name, so it never counts as the better source.
  if (isKissKH(label)) return false;
  const sound = /audio:([^·]+)/.exec(label.toLowerCase())?.[1];
  if (!sound || /multi|dual|original/.test(sound)) return true;
  return (LANGUAGES[language] ?? []).some((n) => n.length > 3 && sound.includes(n));
}

/** Releases that may have sound in this language first, KissKH last. */
function soundFirst<T extends { label: string }>(list: T[], language: string): T[] {
  const rank = (r: T) => (mayHaveSound(r.label, language) ? 0 : isKissKH(r.label) ? 2 : 1);
  return [0, 1, 2].flatMap((n) => list.filter((r) => rank(r) === n));
}

/** Only the tracks in these languages. When there are none, the ones that do not say their language, which may well be it. */
function onlyIn<T extends { lang?: string; title?: string }>(list: T[], languages: string[]): T[] {
  const known = list.filter((t) => languages.some((l) => bestInLanguage([t], l)));
  if (known.length > 0) return known;
  return list.filter((t) => !langCode(t.lang) && !Object.keys(LANGUAGES).some((l) => bestInLanguage([t], l)));
}

function langLabel(code?: string, title?: string, id?: number): string {
  const c = langCode(code);
  const names = LANGUAGES[c];
  const word = names?.[names.length - 1];
  const language = word ? word[0].toUpperCase() + word.slice(1) : c.toUpperCase();
  // A name that is only the web address of whoever made the file says nothing about the track.
  const t = (title?.trim() ?? "").replace(/^\S+\.(tv|com|net|org|to|me|cc|in|co|xyz|info|lol|ws)$/i, "");
  if (!t) return language || `Track ${id ?? 1}`;
  // "SDH" alone does not say which language it is.
  return !language || t.toLowerCase().includes(language.toLowerCase()) ? t : `${language} · ${t}`;
}

function originFromCountry(country?: string | null): { code: string; name: string } | null {
  // Of several countries the first one is the main one.
  const c = (country ?? "").split(",")[0].trim().toLowerCase();
  if (!c) return null;
  if (c.includes("korea")) return { code: "ko", name: "korean" };
  if (c.includes("japan")) return { code: "ja", name: "japanese" };
  if (c.includes("china") || c.includes("taiwan") || c.includes("hong kong")) return { code: "zh", name: "chinese" };
  if (c.includes("india")) return { code: "hi", name: "hindi" };
  if (c.includes("spain") || c.includes("mexico") || c.includes("argentina")) return { code: "es", name: "spanish" };
  if (c.includes("france")) return { code: "fr", name: "french" };
  if (c.includes("germany")) return { code: "de", name: "german" };
  if (c.includes("italy")) return { code: "it", name: "italian" };
  if (c.includes("thailand")) return { code: "th", name: "thai" };
  if (c.includes("turkey")) return { code: "tr", name: "turkish" };
  if (c.includes("russia")) return { code: "ru", name: "russian" };
  if (c.includes("brazil") || c.includes("portugal")) return { code: "pt", name: "portuguese" };
  if (c.includes("united states") || c === "usa" || c.includes("united kingdom") || c.includes("canada") || c.includes("australia")) return { code: "en", name: "english" };
  return null;
}

export function Player({ anime, episode, input: given }: Props) {
  const input = useMemo(() => given || (isCinema(anime) ? "" : savedMirror(anime.id, episode)), [anime, episode, given]);
  const nav = useNav();
  const handle = useRef<StreamHandle | null>(null);
  const mpvReady = useRef(false);
  const hideTimer = useRef<number>(0);
  const toastTimer = useRef<number>(0);
  const activeInput = useRef(input);
  const scrubbing = useRef(false);
  const pendingSeek = useRef<number | null>(null);
  const seekingTo = useRef<number | null>(null);
  const seekedAt = useRef(0);
  /** Sources that did not play, so the next try picks another one. */
  const failed = useRef(new Set<string>());
  const handovers = useRef(0);
  /** Looking for a source with the original sound of a Japanese or Korean title. `dubbed` is the first one that at
   *  least has English, `use` is that one once no source turned out to have the original. */
  const sound = useRef<{ tries: number; dubbed: string | null; use: string | null }>({ tries: 0, dubbed: null, use: null });
  const releases = useRef<string[]>([]);
  const reopened = useRef({ count: 0, at: 0 });
  const skipped = useRef({ intro: false, outro: false });
  const advanced = useRef(false);
  const gone = useRef(false);
  const listed = useRef(false);
  const autoAudioDone = useRef(false);
  const autoSubDone = useRef(false);
  /** Every subtitle for this stream that comes from outside the video has been added (or there is none). */
  const [outsideDone, setOutsideDone] = useState(false);
  const currentStream = useRef<string | null>(null);
  const autoQualityDone = useRef(false);
  const externalSubsLoaded = useRef(false);
  const subDelayRef = useRef(0);
  const timeRef = useRef(0);
  const durationRef = useRef(0);
  const playingRef = useRef(false);
  const timing = useRef({ begin: performance.now(), stream: 0, loaded: 0 });

  const [prefs, setPrefs] = usePlayerPrefs();
  const [stream, setStream] = useState<StreamHandle | null>(null);
  const [error, setError] = useState<CoreError | null>(null);
  const [attempt, setAttempt] = useState(0);
  const [ready, setReady] = useState<number | null>(null);
  const [playing, setPlaying] = useState(false);
  const [time, setTime] = useState(0);
  const [buffered, setBuffered] = useState(0);
  const [duration, setDuration] = useState(0);
  const [speed, setSpeed] = useState(1);
  const [muted, setMuted] = useState(false);
  const [boost, setBoost] = useState(0);
  const [subsOn, setSubsOn] = useState(true);
  const [subDelay, setSubDelay] = useState(0);
  const [audioId, setAudioId] = useState<number | null>(null);
  const [subId, setSubId] = useState<number | null>(null);
  const [videoId, setVideoId] = useState<number | "auto">("auto");
  const [mpvTracks, setMpvTracks] = useState<MpvTrack[]>([]);
  const [videoSize, setVideoSize] = useState({ w: 0, h: 0 });
  const [showControls, setShowControls] = useState(true);
  const [isFullscreen, setIsFullscreen] = useState(false);
  const isFullscreenRef = useRef(false);
  isFullscreenRef.current = isFullscreen;
  const [locked, setLocked] = useState(false);
  const lockedRef = useRef(false);
  lockedRef.current = locked;
  const [nextEp, setNextEp] = useState<number | null>(null);
  const [menu, setMenu] = useState<Menu>(null);
  const [sub, setSub] = useState<Sub>(null);
  const [stats, setStats] = useState(false);
  const [toast, setToast] = useState<string | null>(null);
  const [mirrorList, setMirrorList] = useState<Candidate[] | null>(null);
  const [aniSkip, setSkip] = useState<SkipTimes>({ intro: null, outro: null });

  const details = useAsync(() => api.details(anime.id), [anime.id]);
  const waitingForDetails = details.loading && !details.data;
  const expectedMinutes = details.data?.episode_list.find((e) => e.number === episode)?.duration_min ?? null;
  const episodeTitle = details.data?.episode_list.find((e) => e.number === episode)?.title ?? null;
  const malId = details.data?.mal_id ?? null;
  const originLang = useMemo(() => originFromCountry(details.data?.country), [details.data?.country]);
  const originLangRef = useRef(originLang);
  originLangRef.current = originLang;
  const waitingRef = useRef(true);
  waitingRef.current = details.data == null && details.error == null;

  const audioPrefKey = `audio_pref:${anime.id}`;
  const subPrefKey = `sub_pref:${anime.id}`;

  const say = useCallback((text: string, ms = 2000) => {
    setToast(text);
    clearTimeout(toastTimer.current);
    toastTimer.current = window.setTimeout(() => setToast(null), ms);
  }, []);

  // A stream with several qualities carries the same sound once per quality, without names. Those are copies, not a choice.
  const audioTracks = useMemo(() => {
    const all = mpvTracks.filter((t) => t.type === "audio");
    const qualities = mpvTracks.filter((t) => t.type === "video").length;
    if (all.length > 1 && all.length === qualities && all.every((t) => !t.lang && !t.title)) return [];
    // English and the language the title was made in. A video with neither shows what it has.
    const english = onlyIn(all, ["en", ...soundOrder(originLang?.code, !isCinema(anime))]);
    return english.length > 0 ? english : all;
  }, [anime, mpvTracks, originLang]);
  // The app shows English subtitles only.
  const subTracks = useMemo(() => onlyIn(mpvTracks.filter((t) => t.type === "sub"), ["en"]), [mpvTracks]);
  const videoTracks = useMemo(() => {
    const seen = new Set<string>();
    return mpvTracks
      .filter((t) => t.type === "video")
      .sort((a, b) => (b["demux-h"] ?? 0) - (a["demux-h"] ?? 0))
      .filter((t) => {
        const key = (t["demux-h"] ?? 0) > 0 ? `${t["demux-h"]}p` : `Track ${t.id}`;
        if (seen.has(key)) return false;
        seen.add(key);
        return true;
      });
  }, [mpvTracks]);

  // AniSkip opening/ending times.
  const length = Math.round(duration);
  useEffect(() => {
    if (!length) setSkip({ intro: null, outro: null });
    if (malId === null) return;
    let live = true;
    api.skipTimes(malId, episode, length).then((t) => live && setSkip(t), () => {});
    return () => { live = false; };
  }, [malId, episode, length]);

  // Next/prev episode calculation.
  useEffect(() => {
    const list = details.data?.episode_list;
    if (!isCinema(anime) || !list) return;
    const i = list.findIndex((e) => e.number === episode);
    const next = list.slice(i + 1).find((e) => e.aired);
    setNextEp(i >= 0 && next ? next.number : null);
  }, [anime, details.data, episode]);

  const prevEp = (() => {
    if (!isCinema(anime)) return episode > 1 ? episode - 1 : null;
    const list = details.data?.episode_list ?? [];
    const i = list.findIndex((e) => e.number === episode);
    return i > 0 ? list[i - 1].number : null;
  })();
  const total = anime.episodes ?? details.data?.episode_list.length ?? null;

  // Save watch progress periodically and on pause/leave.
  const save = useCallback(() => {
    if (!durationRef.current || !isFinite(durationRef.current)) return;
    // Nothing has played yet: saving now would wipe the place kept from last time.
    if (timeRef.current <= 0) return;
    api.saveProgress(anime.id, episode, timeRef.current, durationRef.current).catch(() => {});
  }, [anime.id, episode]);

  useEffect(() => {
    const timer = setInterval(() => {
      if (playingRef.current) save();
    }, SAVE_EVERY_MS);
    return () => {
      clearInterval(timer);
      save();
    };
  }, [save]);

  useEffect(() => {
    if (playing && !listed.current) {
      listed.current = true;
      api.startWatching(anime).catch(() => {});
    }
  }, [playing, anime]);

  // Discord Rich Presence.
  useEffect(() => {
    if (!stream) return;
    let live = true;
    void api.getSetting("discord_presence").then((on) => {
      if (!live || on === "off") return;
      const label = episodeName(anime, episode);
      if (playing) api.setPresence(anime.title, label, anime.cover_url, Math.floor(Date.now() / 1000 - timeRef.current)).catch(() => {});
      else if (durationRef.current > 0) api.setPresence(anime.title, `${label} (paused)`, anime.cover_url, null).catch(() => {});
    }, () => {});
    return () => { live = false; };
  }, [playing, stream, anime, episode]);
  useEffect(() => () => void api.clearPresence().catch(() => {}), []);

  useEffect(() => {
    const off = listen("kitsu://hide-to-tray", () => {
      if (mpvReady.current) void setProperty("pause", true).catch(() => {});
      void api.clearPresence().catch(() => {});
    });
    return () => { void off.then((f) => f()); };
  }, []);

  useEffect(() => {
    gone.current = false;
    return () => {
      gone.current = true;
      clearTimeout(toastTimer.current);
      clearTimeout(hideTimer.current);
    };
  }, []);

  const wake = useCallback(() => {
    setShowControls(true);
    clearTimeout(hideTimer.current);
    hideTimer.current = window.setTimeout(() => {
      if (playingRef.current) setShowControls(false);
    }, HIDE_AFTER_MS);
  }, []);

  const syncPlaying = useCallback((isPlaying: boolean) => {
    if (playingRef.current === isPlaying) return;
    playingRef.current = isPlaying;
    setPlaying(isPlaying);
    if (isPlaying) wake();
    else {
      clearTimeout(hideTimer.current);
      setShowControls(true);
      save();
    }
  }, [save, wake]);
  const syncPlayingRef = useRef(syncPlaying);
  syncPlayingRef.current = syncPlaying;

  const toggle = useCallback(() => {
    if (!mpvReady.current) return;
    const nextPaused = playingRef.current;
    void command("cycle", ["pause"])
      .catch(() => setProperty("pause", nextPaused))
      .then(() => getProperty("pause", "flag"))
      .then((p) => {
        if (typeof p === "boolean" || typeof p === "number") syncPlayingRef.current(!p);
      })
      .catch(() => {});
  }, []);

  const seekTo = useCallback((to: number) => {
    if (!mpvReady.current || !durationRef.current) return;
    const target = Math.max(0, Math.min(durationRef.current, to));
    seekingTo.current = target;
    seekedAt.current = performance.now();
    timeRef.current = target;
    setTime(target);
    void command("seek", [target, "absolute"]).catch(() => {});
  }, []);

  const seekBy = useCallback((s: number) => {
    if (durationRef.current) seekTo(timeRef.current + s);
  }, [seekTo]);

  useEffect(() => {
    const win = getCurrentWindow();
    let live = true;
    const sync = () => {
      void win.isFullscreen().then((f) => {
        if (!live) return;
        isFullscreenRef.current = f;
        setIsFullscreen(f);
      }, () => {});
    };
    sync();
    const off = win.onResized(sync);
    return () => {
      live = false;
      void off.then((f) => f());
    };
  }, []);

  // Native window fullscreen keeps the WebView transparent so libmpv remains visible behind it.
  const setWindowFullscreen = useCallback(async (next: boolean) => {
    const win = getCurrentWindow();
    isFullscreenRef.current = next;
    setIsFullscreen(next);
    window.dispatchEvent(new CustomEvent("kitsu:fullscreen", { detail: next }));
    try {
      await win.setFullscreen(next);
    } catch {
      const actual = await win.isFullscreen().catch(() => false);
      isFullscreenRef.current = actual;
      setIsFullscreen(actual);
      window.dispatchEvent(new CustomEvent("kitsu:fullscreen", { detail: actual }));
    }
  }, []);

  const fullscreen = useCallback(() => {
    void setWindowFullscreen(!isFullscreenRef.current);
  }, [setWindowFullscreen]);

  const leave = useCallback(() => {
    gone.current = true;
    save();
    if (isFullscreenRef.current) void setWindowFullscreen(false);
    stopMpv();
    nav.back();
  }, [nav, save, setWindowFullscreen]);

  const playEpisode = useCallback(async (n: number) => {
    save();
    const saved = savedMirror(anime.id, n);
    if (saved) return nav.replace({ name: "player", anime, episode: n, input: saved });
    say(`Finding ${episodeName(anime, n).toLowerCase()}`, 15000);
    try {
      const list = byCodec(await api.releases(anime, n), getCodec());
      if (gone.current) return;
      if (list[0]) return nav.replace({ name: "player", anime, episode: n, input: list[0].magnet });
      say(`${episodeName(anime, n)} is not available yet`, 5000);
    } catch (e) {
      say((e as { message?: string })?.message ?? "Could not find the next episode", 5000);
    }
  }, [anime, nav, save, say]);

  const finish = useCallback(() => {
    if (advanced.current) return;
    advanced.current = true;
    save();
    void api.finishEpisode(anime.id, episode).catch(() => {});
    if (prefs.autoNext && nextEp !== null) {
      say(`Next: ${episodeName(anime, nextEp)}`);
      void playEpisode(nextEp);
    }
  }, [anime, episode, nextEp, playEpisode, prefs.autoNext, save, say]);

  // The mpv listeners are set up once per stream, so they reach the newest version through a ref.
  const finishRef = useRef(finish);
  finishRef.current = finish;

  /** A length far under the episode's real one means only part of it is known, so its end is not the real end. */
  const wholeLength = !expectedMinutes || duration >= expectedMinutes * 60 * 0.5;
  const wholeLengthRef = useRef(wholeLength);
  wholeLengthRef.current = wholeLength;

  /** The source opened but never played: try the next one, unless this one was picked by hand. */
  const sourceFailed = useCallback(() => {
    if (activeInput.current) failed.current.add(activeInput.current);
    if (handovers.current < 5 && !(isCinema(anime) && input && autoState.manual)) {
      handovers.current++;
      say("That source did not play. Trying another", 4000);
      setAttempt((n) => n + 1);
    } else if (sound.current.dubbed && !sound.current.use) {
      sound.current.use = sound.current.dubbed;
      setAttempt((n) => n + 1);
    } else {
      setError({ kind: "NotFound", message: "This video isn't available right now. Try again, or pick another source." });
    }
  }, [anime, input, say]);

  /** The video stopped. At the end that finishes the episode. Anywhere else the connection dropped, so it opens again there. */
  const stopped = useCallback(() => {
    const total = durationRef.current;
    if (!total) return sourceFailed();
    if (timeRef.current >= total - 5 && wholeLengthRef.current) return finishRef.current();
    save();
    const r = reopened.current;
    if (Math.abs(timeRef.current - r.at) > 60) r.count = 0;
    r.at = timeRef.current;
    if (r.count >= 3) {
      setError({ kind: "NotFound", message: "The stream keeps stopping. Try again to pick up where you were." });
      return;
    }
    r.count++;
    say("The stream stopped. Reconnecting", 4000);
    setAttempt((n) => n + 1);
  }, [save, say, sourceFailed]);
  const stoppedRef = useRef(stopped);
  stoppedRef.current = stopped;

  const applyVolume = useCallback((v: number, b = boost) => {
    setPrefs({ volume: v });
    setMuted(false);
    if (!mpvReady.current) return;
    void setProperty("mute", false).catch(() => {});
    void setProperty("volume", Math.round(Math.max(0, Math.min(1, v)) * 100 * (1 + b * 0.5))).catch(() => {});
  }, [boost, setPrefs]);

  const applyBoost = useCallback((b: number) => {
    setBoost(b);
    if (!mpvReady.current) return;
    void setProperty("volume", Math.round(Math.max(0, Math.min(1, prefs.volume)) * 100 * (1 + b * 0.5))).catch(() => {});
  }, [prefs.volume]);

  const toggleMute = useCallback(() => {
    if (!mpvReady.current) return;
    const next = !muted;
    setMuted(next);
    void setProperty("mute", next).catch(() => {});
  }, [muted]);

  const applyFit = useCallback((fit: Fit) => {
    setPrefs({ fit });
    if (!mpvReady.current) return;
    if (fit === "fill") {
      void setProperty("keepaspect", false).catch(() => {});
      void setProperty("panscan", 0).catch(() => {});
    } else if (fit === "cover") {
      void setProperty("keepaspect", true).catch(() => {});
      void setProperty("panscan", 1).catch(() => {});
    } else {
      void setProperty("keepaspect", true).catch(() => {});
      void setProperty("panscan", 0).catch(() => {});
    }
  }, [setPrefs]);

  // Track ids must be sent to mpv as text: as a number the plugin passes a decimal, which mpv rejects.
  const pickAudio = useCallback((t: MpvTrack, remember = true) => {
    setAudioId(t.id);
    if (mpvReady.current) void setProperty("aid", String(t.id)).catch(() => {});
    if (remember) {
      const val = t.lang?.trim()
        ? `lang:${t.lang.trim().toLowerCase()}`
        : t.title?.trim()
          ? `label:${t.title.trim().toLowerCase()}`
          : `idx:${t.id}`;
      void api.setSetting(audioPrefKey, val).catch(() => {});
    }
    say(`Audio: ${langLabel(t.lang, t.title, t.id)}`);
  }, [audioPrefKey, say]);

  const pickSub = useCallback((t: MpvTrack | null, remember = true) => {
    if (!t) {
      setSubsOn(false);
      if (mpvReady.current) void setProperty("sub-visibility", false).catch(() => {});
      if (remember) {
        autoSubDone.current = true;
        void api.setSetting(subPrefKey, "off").catch(() => {});
      }
      return;
    }
    // A choice made by hand is not replaced by the automatic one.
    if (remember) autoSubDone.current = true;
    setSubId(t.id);
    setSubsOn(true);
    if (mpvReady.current) {
      void setProperty("sid", String(t.id)).catch(() => {});
      void setProperty("sub-visibility", true).catch(() => {});
    }
    if (remember) {
      const label = langLabel(t.lang, t.title, t.id).toLowerCase();
      const val = t.lang?.trim() ? `lang:${t.lang.trim().toLowerCase()}` : `label:${label}`;
      void api.setSetting(subPrefKey, val).catch(() => {});
    }
  }, [subPrefKey]);

  const toggleSubs = useCallback(() => {
    if (subTracks.length === 0) return say("This video has no subtitles the player can show");
    if (subsOn) pickSub(null, true);
    else pickSub(subTracks.find((t) => t.id === subId) ?? subTracks[0], true);
  }, [pickSub, say, subId, subTracks, subsOn]);

  const nudgeSubDelay = useCallback((bySec: number) => {
    const next = Math.max(-10, Math.min(10, Math.round((subDelayRef.current + bySec) * 100) / 100));
    subDelayRef.current = next;
    setSubDelay(next);
    if (mpvReady.current) void setProperty("sub-delay", next).catch(() => {});
    say(`Subtitle delay: ${next > 0 ? "+" : ""}${next.toFixed(2)}s`);
  }, [say]);

  const resetSubDelay = useCallback(() => {
    subDelayRef.current = 0;
    setSubDelay(0);
    if (mpvReady.current) void setProperty("sub-delay", 0).catch(() => {});
    say("Subtitle delay reset");
  }, [say]);

  const takeScreenshot = useCallback(() => {
    if (!mpvReady.current) return;
    const stamp = new Date().toISOString().replace(/[:.]/g, "-");
    void command("screenshot", ["video"])
      .then(() => say(`Screenshot saved (${stamp})`))
      .catch(() => say("Could not take a screenshot"));
  }, [say]);

  /** Changes the quality. When every quality carries its own copy of the sound, that copy comes along. */
  const setQuality = useCallback(async (id: number | "auto") => {
    const video = mpvTracks.filter((t) => t.type === "video");
    const sound = mpvTracks.filter((t) => t.type === "audio");
    await setProperty("vid", String(id)).catch(() => {});
    if (sound.length < 2 || audioTracks.length > 0) return;
    const at = video.findIndex((t) => t.id === id);
    await setProperty("aid", at < 0 ? "auto" : String(sound[at].id)).catch(() => {});
  }, [audioTracks.length, mpvTracks]);

  const pickQuality = useCallback((id: number | "auto", label = "auto") => {
    setVideoId(id);
    void api.setSetting("quality_pref", id === "auto" ? "auto" : label).catch(() => {});
    if (!mpvReady.current) return;
    void setQuality(id);
  }, [setQuality]);

  // Open stream through core.
  useEffect(() => {
    let live = true;
    setError(null);
    setStream(null);
    setPlaying(false);
    playingRef.current = false;
    setDuration(0);
    durationRef.current = 0;
    setTime(0);
    timeRef.current = 0;
    setBuffered(0);
    setMpvTracks([]);
    seekingTo.current = null;
    autoAudioDone.current = false;
    autoSubDone.current = false;
    autoQualityDone.current = false;
    externalSubsLoaded.current = false;
    currentStream.current = null;
    setOutsideDone(false);
    setVideoId("auto");
    subDelayRef.current = 0;
    setSubDelay(0);
    activeInput.current = input;
    (async () => {
      const tried = new Set<string>();
      const tryOpen = async (src: string) => {
        tried.add(src);
        activeInput.current = src;
        return api.openStream(anime.id, episode, src);
      };

      let lastErr: unknown = null;
      let h: StreamHandle | null = null;
      const autoKey = `${anime.id}:${episode}`;
      if (isCinema(anime)) {
        if (!input || autoState.key !== autoKey) {
          autoState.key = autoKey;
          autoState.failed = new Set();
          autoState.manual = false;
        }
      }
      const first = sound.current.use ?? (input && !failed.current.has(input) ? input : null);
      if (first) {
        try {
          h = await tryOpen(first);
        } catch (e) {
          lastErr = e;
        }
      }
      if (!h && live) {
        const list = await api.releases(anime, episode);
        if (!live) return;
        setMirrorList(list);
        // The country says which sound to look for. It comes with the details, so give those a moment.
        for (let i = 0; isCinema(anime) && waitingRef.current && live && i < 15; i++) await new Promise((r) => setTimeout(r, 200));
        if (!live) return;
        const wanted = soundOrder(originLangRef.current?.code, false)[0];
        releases.current = list.filter((c) => mayHaveSound(c.label, wanted)).map((c) => c.magnet);
        const ordered = isCinema(anime) ? soundFirst(autoOrder(list), wanted).filter((c) => !autoState.failed.has(c.magnet)) : list;
        const candidates = ordered.filter((c) => !tried.has(c.magnet) && !failed.current.has(c.magnet)).slice(0, isCinema(anime) ? 8 : 6);
        if (candidates.length === 0 && !lastErr) {
          setError({ kind: "NotFound", message: "No stream found for this episode yet" });
          return;
        }
        for (const c of candidates) {
          if (!live) return;
          try {
            h = await tryOpen(c.magnet);
            break;
          } catch (e) {
            lastErr = e;
          }
        }
      }
      if (!h && live && sound.current.dubbed && !sound.current.use) {
        sound.current.use = sound.current.dubbed;
        h = await tryOpen(sound.current.use).catch((e) => { lastErr = e; return null; });
      }
      if (!live) {
        if (h) void api.closeStream(h.stream_id);
        return;
      }
      if (!h) {
        setError(toCoreError(lastErr ?? { kind: "NotFound", message: "No working stream found" }));
        return;
      }
      handle.current = h;
      currentStream.current = h.stream_id;
      timing.current.stream = performance.now();
      // Shown, and saved, as the place in the video until playback reports its own.
      timeRef.current = h.resume_s;
      setStream(h);
    })().catch((e) => live && setError(toCoreError(e)));
    if (!isCinema(anime)) api.nextEpisode(episode, anime.episodes).then((n) => live && setNextEp(n), () => {});
    return () => {
      live = false;
      if (handle.current) void api.closeStream(handle.current.stream_id);
      handle.current = null;
    };
  }, [anime, episode, input, attempt]);

  // Initialize libmpv, observe properties, and load the stream URL.
  useEffect(() => {
    if (!stream) return;
    let live = true;
    const unlisteners: (() => void)[] = [];
    const detach = () => {
      for (const fn of unlisteners.splice(0)) fn();
    };
    mpvReady.current = false;
    (async () => {
      try {
        await queued(async () => {
          if (!live) return;
          // Subscribe before init so initial property values (like pause=false) are never missed.
          unlisteners.push(await observeProperties(OBSERVED_PROPERTIES, ({ name, data }) => {
            if (!live) return;
            switch (name) {
              case "pause": {
                if (typeof data !== "boolean" && typeof data !== "number") break;
                syncPlayingRef.current(!data);
                break;
              }
              case "time-pos": {
                if (typeof data !== "number" || !isFinite(data)) break;
                if (scrubbing.current) break;
                if (seekingTo.current !== null) {
                  // A jump can land a little off target. Without a limit the time shown would stay stuck.
                  if (Math.abs(data - seekingTo.current) < 2 || performance.now() - seekedAt.current > 5000) seekingTo.current = null;
                  else break;
                }
                timeRef.current = data;
                setTime(data);
                break;
              }
              case "duration": {
                if (typeof data !== "number" || !isFinite(data) || data <= 0) break;
                const firstDuration = !durationRef.current;
                if (firstDuration) {
                  timing.current.loaded = performance.now();
                  if (activeInput.current && !isCinema(anime)) saveMirror(anime.id, episode, activeInput.current);
                }
                durationRef.current = data;
                setDuration(data);
                if (firstDuration && playingRef.current) wake();
                break;
              }
              case "demuxer-cache-time": {
                if (typeof data === "number" && isFinite(data)) setBuffered(data);
                break;
              }
              case "mute": {
                setMuted(Boolean(data));
                break;
              }
              case "speed": {
                if (typeof data === "number" && isFinite(data)) setSpeed(data);
                break;
              }
              case "sub-visibility": {
                setSubsOn(Boolean(data));
                break;
              }
              case "aid": {
                if (typeof data === "number") setAudioId(data);
                break;
              }
              case "sid": {
                if (typeof data === "number") setSubId(data);
                break;
              }
              case "vid": {
                if (typeof data === "number") setVideoId(data);
                else if (data === "auto") setVideoId("auto");
                break;
              }
              case "video-params/w": {
                if (typeof data === "number") setVideoSize((p) => ({ ...p, w: data }));
                break;
              }
              case "video-params/h": {
                if (typeof data === "number") setVideoSize((p) => ({ ...p, h: data }));
                break;
              }
              case "eof-reached": {
                if (data === true) stoppedRef.current();
                break;
              }
              case "track-list": {
                if (!Array.isArray(data)) break;
                const list = (data as MpvTrack[]).filter((t) => t && typeof t.id === "number");
                setMpvTracks(list);
                const selAudio = list.find((t) => t.type === "audio" && t.selected);
                if (selAudio) setAudioId(selAudio.id);
                const selSub = list.find((t) => t.type === "sub" && t.selected);
                if (selSub) setSubId(selSub.id);
                break;
              }
            }
          }));

          unlisteners.push(await listenEvents((e) => {
            if (live && e.event === "end-file" && e.reason === "error") stoppedRef.current();
          }));

          if (!live) {
            detach();
            return;
          }

          await init({
            initialOptions: {
              vo: "gpu-next",
              hwdec: "auto-safe",
              "keep-open": "yes",
              "force-window": "yes",
              "sub-auto": "no",
              "volume-max": 150,
              volume: Math.round(Math.max(0, Math.min(1, prefs.volume)) * 100),
              "sub-scale": SUB_SCALE[prefs.subSize],
              "sub-border-style": prefs.subStyle === "box" ? "opaque-box" : "outline-and-shadow",
              cache: "yes",
              "cache-secs": 60,
              "demuxer-max-bytes": "150MiB",
            },
            observedProperties: OBSERVED_PROPERTIES,
          });
        });
        // Left while starting: the cleanup has already queued the shutdown.
        if (!live) {
          detach();
          return;
        }
        mpvReady.current = true;
        applyFit(prefs.fit);

        const resumeOpt = stream.resume_s > 0 ? `start=${stream.resume_s.toFixed(1)}` : "";
        await command("loadfile", resumeOpt ? [stream.url, "replace", -1, resumeOpt] : [stream.url, "replace"]);
        await setProperty("pause", false);
        const paused = await getProperty("pause", "flag").catch(() => false);
        if (!live) return;
        syncPlayingRef.current(!paused);
      } catch (e) {
        if (live) {
          setError({ kind: "Invalid", message: e instanceof Error ? e.message : "Could not start the video player" });
        }
      }
    })();
    return () => {
      live = false;
      mpvReady.current = false;
      detach();
      stopMpv();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [stream]);

  // Apply subtitle style/size changes live.
  useEffect(() => {
    if (!mpvReady.current) return;
    void setProperty("sub-scale", SUB_SCALE[prefs.subSize]).catch(() => {});
    void setProperty("sub-border-style", prefs.subStyle === "box" ? "opaque-box" : "outline-and-shadow").catch(() => {});
  }, [prefs.subSize, prefs.subStyle]);

  // Load external subtitles via libmpv `sub-add`:
  // - Always load HLS/saved local VTT tracks from the stream itself.
  // - Movies and shows also get OpenSubtitles v3 when the video has no full English subtitles.
  const subTracksRef = useRef(subTracks);
  subTracksRef.current = subTracks;
  useEffect(() => {
    if (!stream || !duration || externalSubsLoaded.current) return;
    const id = stream.stream_id;
    const mine = () => currentStream.current === id && mpvReady.current;
    const timer = window.setTimeout(async () => {
      if (!mine() || externalSubsLoaded.current) return;
      externalSubsLoaded.current = true;
      const inside = bestInLanguage(subTracksRef.current, "en");
      const includeFallback = isCinema(anime) && (!inside || trackRank(inside.title) === 2);
      const found = await api.subtitleUrls(id, includeFallback).catch(() => []);
      if (!mine()) return;
      // Adding one downloads it, so only the English ones are added.
      for (const s of onlyIn(found.map((f) => ({ ...f, lang: f.language, title: f.label })), ["en"])) {
        if (!mine()) return;
        try {
          if (s.referer) await setProperty("http-header-fields", `Referer: ${s.referer}`).catch(() => {});
          await command("sub-add", [s.url, "auto", s.label, s.language]);
        } catch { /* skip unreadable subtitle URL */ }
        if (s.referer && mine()) await setProperty("http-header-fields", "").catch(() => {});
      }
      // The player reports the new tracks a moment after they are added.
      window.setTimeout(() => { if (mine()) setOutsideDone(true); }, 300);
    }, 800);
    return () => clearTimeout(timer);
  }, [anime, duration, stream]);

  // Auto-select remembered audio track (or show's country language).
  useEffect(() => {
    // The show's country decides the language when nothing was saved, so wait for the details.
    if (autoAudioDone.current || audioTracks.length === 0 || waitingForDetails) return;
    autoAudioDone.current = true;
    void api.getSetting(audioPrefKey).catch(() => null).then((pref) => {
      let chosen: MpvTrack | undefined;
      if (pref?.startsWith("lang:")) {
        chosen = bestInLanguage(audioTracks, langCode(pref.slice(5)));
      } else if (pref?.startsWith("label:")) {
        const want = pref.slice(6);
        chosen = audioTracks.find((t) => langLabel(t.lang, t.title, t.id).toLowerCase() === want || (t.title ?? "").toLowerCase() === want);
      } else if (pref?.startsWith("idx:")) {
        const want = Number(pref.slice(4));
        chosen = audioTracks.find((t) => t.id === want);
      }
      for (const l of soundOrder(originLangRef.current?.code, !isCinema(anime))) chosen ??= bestInLanguage(audioTracks, l);
      const s = sound.current;
      const now = activeInput.current;
      const auto = isCinema(anime) && !(input && autoState.manual) && !s.use;
      // A sound picked by hand for this title is kept, whatever its language.
      if (auto && !pref && now && dubbedOnly(audioTracks, originLangRef.current?.code)) {
        if (chosen) s.dubbed ??= now;
        const more = releases.current.some((m) => m !== now && !failed.current.has(m) && !autoState.failed.has(m));
        if (more && s.tries < 4) {
          s.tries++;
          failed.current.add(now);
          say("That source is dubbed. Looking for the original sound", 4000);
          setAttempt((n) => n + 1);
          return;
        }
        if (s.dubbed && s.dubbed !== now) {
          s.use = s.dubbed;
          say("The original sound is not available. Playing in English", 4000);
          setAttempt((n) => n + 1);
          return;
        }
      }
      if (chosen && chosen.id !== audioId) pickAudio(chosen, false);
    });
  }, [anime, audioId, audioPrefKey, audioTracks, input, pickAudio, say, waitingForDetails]);

  // Auto-select the remembered subtitle track, or else the English one.
  useEffect(() => {
    if (autoSubDone.current || subTracks.length === 0) return;
    let live = true;
    void api.getSetting(subPrefKey).catch(() => null).then((saved) => {
      if (!live || autoSubDone.current) return;
      const done = (t: MpvTrack | null) => {
        autoSubDone.current = true;
        pickSub(t, false);
      };
      if (saved === "off") return done(null);
      let pick: MpvTrack | undefined;
      if (saved?.startsWith("label:")) {
        const want = saved.slice(6);
        pick = subTracks.find((t) => langLabel(t.lang, t.title, t.id).toLowerCase() === want) ?? bestInLanguage(subTracks, langCode(want));
      } else if (saved?.startsWith("lang:")) {
        pick = bestInLanguage(subTracks, langCode(saved.slice(5)));
      }
      pick ??= bestInLanguage(subTracks, "en");
      if (pick && (trackRank(pick.title) < 2 || outsideDone)) return done(pick);
      // The right one may still be on its way from outside. Another language is only used when nothing else comes.
      if (outsideDone) done(pick ?? subTracks.find((t) => trackRank(t.title) < 2) ?? subTracks[0]);
    });
    return () => { live = false; };
  }, [outsideDone, pickSub, subPrefKey, subTracks]);

  // Auto-select remembered video quality.
  useEffect(() => {
    if (autoQualityDone.current || videoTracks.length < 2) return;
    autoQualityDone.current = true;
    void api.getSetting("quality_pref").catch(() => null).then((pref) => {
      if (!pref || pref === "auto") return;
      const match = videoTracks.find((t) => ((t["demux-h"] ?? 0) > 0 ? `${t["demux-h"]}p` : `Track ${t.id}`) === pref);
      if (match) {
        setVideoId(match.id);
        if (mpvReady.current) void setQuality(match.id);
      }
    });
  }, [setQuality, videoTracks]);

  // Auto skip intro/outro + near-end finish check.
  useEffect(() => {
    if (!duration) return;
    if (duration > 30 && wholeLength && time >= duration - 0.5) finish();
    const { intro, outro } = aniSkip;
    if (prefs.autoSkipIntro && intro && !skipped.current.intro && time >= intro.start && time < intro.end - 1) {
      skipped.current.intro = true;
      seekTo(intro.end);
      say("Skipped intro");
    }
    if (prefs.autoSkipOutro && outro && !skipped.current.outro && time >= outro.start && time < outro.end - 1) {
      skipped.current.outro = true;
      seekTo(outro.end >= duration - 2 ? duration - 1 : outro.end);
      say("Skipped outro");
    }
  }, [aniSkip, duration, finish, prefs.autoSkipIntro, prefs.autoSkipOutro, say, seekTo, time, wholeLength]);

  // Fetch mirror list in background only when an input URL was already passed (otherwise openStream fetches it).
  useEffect(() => {
    if (!input) return;
    let live = true;
    api.releases(anime, episode).then((l) => live && setMirrorList(l), () => {});
    return () => { live = false; };
  }, [anime, episode, input]);

  // Prefetch next episode sources while playing.
  useEffect(() => {
    if (!playing || nextEp === null || isCinema(anime)) return;
    const t = window.setTimeout(() => void api.releases(anime, nextEp).catch(() => {}), 15_000);
    return () => clearTimeout(t);
  }, [playing, nextEp, anime]);

  // Stream readiness percent while connecting.
  useEffect(() => {
    if (!stream || duration) return;
    let live = true;
    const timer = setInterval(() => api.streamReady(stream.stream_id).then((r) => live && setReady(r), () => {}), 2000);
    return () => { live = false; clearInterval(timer); };
  }, [stream, duration]);

  // Keyboard shortcuts.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (lockedRef.current) return;
      if (
        e.target instanceof HTMLInputElement ||
        e.target instanceof HTMLSelectElement ||
        e.target instanceof HTMLTextAreaElement ||
        e.metaKey ||
        e.ctrlKey
      ) return;
      const vol = (d: number) => applyVolume(Math.max(0, Math.min(1, prefs.volume + d)));
      const actions: Record<string, () => void> = {
        " ": toggle, k: toggle, ArrowLeft: () => seekBy(-10), ArrowRight: () => seekBy(10),
        ArrowUp: () => vol(0.05), ArrowDown: () => vol(-0.05), m: toggleMute, f: fullscreen,
        d: () => setStats((s) => !s), s: takeScreenshot,
        z: () => nudgeSubDelay(-0.25), x: () => nudgeSubDelay(0.25),
        Escape: () => (menu ? setMenu(null) : isFullscreenRef.current ? void setWindowFullscreen(false) : leave()),
      };
      const run = actions[e.key.length === 1 ? e.key.toLowerCase() : e.key];
      if (run) {
        e.preventDefault();
        run();
        wake();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [applyVolume, fullscreen, leave, menu, nudgeSubDelay, prefs.volume, seekBy, setWindowFullscreen, takeScreenshot, toggle, toggleMute, wake]);

  const targetFromPointer = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!duration) return null;
    const r = e.currentTarget.getBoundingClientRect();
    return Math.max(0, Math.min(1, (e.clientX - r.left) / r.width)) * duration;
  };

  if (error) {
    const offline = error.kind === "Network" && /internet|connect/i.test(error.message);
    return (
      <div className="relative flex h-full flex-col items-center justify-center bg-bg px-8 text-center" style={{ backgroundColor: "#0e0e0e" }}>
        <button onClick={leave} aria-label="Back" className="absolute left-8 top-6 flex h-11 w-11 items-center justify-center transition duration-fast ease-snap hover:opacity-85 active:scale-[0.97]"><Icon name="back" size={26} /></button>
        <div className="flex h-20 w-20 items-center justify-center rounded-full bg-field text-text-muted">
          <svg width="36" height="36" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
            {offline
              ? <><path d="M2 8.8a15 15 0 0120 0M5 12.5a10 10 0 0114 0M8.5 16a5 5 0 017 0" /><path d="M12 20h.01" /><path d="M3 3l18 18" /></>
              : <><circle cx="12" cy="12" r="9" /><path d="M12 7.5v5.5M12 16.5h.01" /></>}
          </svg>
        </div>
        <h2 className="mt-6 font-display text-section font-semibold">{offline ? "You're offline" : "Can't play this right now"}</h2>
        <p role="alert" className="mt-2 max-w-md text-body-l text-text-muted">{error.message}</p>
        <div className="mt-7 flex gap-2.5">
          <Button onClick={() => { failed.current.clear(); handovers.current = 0; sound.current = { tries: 0, dubbed: null, use: null }; reopened.current = { count: 0, at: 0 }; setAttempt((n) => n + 1); }}>Try again</Button>
          <Button variant="secondary" onClick={leave}>Go back</Button>
        </div>
      </div>
    );
  }

  const openMenu = (m: Exclude<Menu, null>) => {
    setSub(null);
    setMenu((cur) => (cur === m ? null : m));
  };

  const fade = `transition-opacity duration-controls ease-snap ${!locked && (showControls || menu || !duration) ? "opacity-100" : "pointer-events-none opacity-0"}`;
  const inIntro = !!aniSkip.intro && time >= aniSkip.intro.start && time < aniSkip.intro.end - 1;
  const inOutro = !!aniSkip.outro && time >= aniSkip.outro.start && time < aniSkip.outro.end - 1;
  const endingZone = duration > 30 && (time >= duration - 25 || (inOutro && !!aniSkip.outro && aniSkip.outro.end >= duration - 2));
  const marks: { label: string; at: number }[] = [
    ...(aniSkip.intro ? [{ label: "Opening starts", at: aniSkip.intro.start }, { label: "Opening ends", at: aniSkip.intro.end }] : []),
    ...(aniSkip.outro ? [{ label: "Ending starts", at: aniSkip.outro.start }] : []),
    ...(nextEp !== null && duration > 30 ? [{ label: "Next episode", at: Math.max(0, duration - 25) }] : []),
  ].filter((m) => m.at > 0 && m.at < duration);
  const cuts = [...new Set(marks.map((m) => m.at))].sort((x, y) => x - y);
  const edges = duration > 0 ? [0, ...cuts, duration] : [0, 1];
  const parts = edges.slice(0, -1).map((start, i) => ({ start, end: edges[i + 1] }));
  const skipAction: { label: string; run: () => void } | null = !playing || !duration
    ? null
    : inIntro && aniSkip.intro
      ? { label: "Skip intro", run: () => { if (aniSkip.intro) seekTo(aniSkip.intro.end); } }
      : endingZone && nextEp !== null
        ? { label: "Next episode", run: () => void playEpisode(nextEp) }
        : inOutro && aniSkip.outro
          ? { label: "Skip outro", run: () => { if (aniSkip.outro) seekTo(Math.min(aniSkip.outro.end, duration - 1)); } }
          : null;

  const isHls = !isCinema(anime) || !!stream?.url.includes(".m3u8");
  const directCandidates = (mirrorList ?? []).filter((c) => !c.magnet.startsWith("magnet:"));
  const activeRelease = (mirrorList ?? []).find((c) => c.magnet === activeInput.current);
  const subRelease = (mirrorList ?? []).find((c) => c.subtitles.includes("Sub"));
  const dubRelease = (mirrorList ?? []).find((c) => c.subtitles.includes("Dub"));
  const audioMode: "Sub" | "Dub" = activeRelease?.subtitles.includes("Dub") ? "Dub" : "Sub";
  const switchAudioMode = (mode: "Sub" | "Dub") => {
    const target = mode === "Dub" ? dubRelease : subRelease;
    if (!target || target.magnet === activeInput.current) return;
    save();
    nav.replace({ name: "player", anime, episode, input: target.magnet });
  };
  const quality = videoId === "auto"
    ? (activeRelease?.quality ?? "Auto")
    : (() => {
        const t = videoTracks.find((x) => x.id === videoId);
        return (t?.["demux-h"] ?? 0) > 0 ? `${t!["demux-h"]}p` : "Auto";
      })();

  return (
    <div
      onMouseMove={wake}
      onClick={() => { if (menu) setMenu(null); else toggle(); }}
      className={`relative h-full overflow-hidden bg-transparent ${showControls || menu ? "" : "cursor-none"}`}
    >
      {/* The window is see-through so mpv can draw behind it. Stay dark while there is nothing to draw yet. */}
      {(!stream || !duration) && <div className="pointer-events-none absolute inset-0 bg-scrim" />}
      <div className={`pointer-events-none absolute inset-0 bg-gradient-to-b from-scrim/65 via-transparent via-30% to-scrim/85 ${fade}`} />

      <div className={`absolute inset-x-8 top-6 flex items-center gap-2.5 ${fade}`} onClick={(e) => e.stopPropagation()}>
        <button onClick={leave} aria-label="Back" className="flex h-11 w-11 items-center justify-center transition duration-fast ease-snap hover:opacity-85 active:scale-[0.97]">
          <Icon name="back" size={26} />
        </button>
        <div className="flex-1" />
        <button onClick={() => { setLocked(true); setMenu(null); }} aria-label="Lock controls" title="Lock controls" className="flex h-11 w-11 items-center justify-center transition duration-fast ease-snap hover:opacity-85 active:scale-[0.97]">
          <Icon name="unlock" size={24} />
        </button>
      </div>

      {locked && (
        <div className="absolute inset-0 z-50" onMouseMove={wake} onClick={wake}>
          <button
            onClick={(e) => { e.stopPropagation(); setLocked(false); wake(); }}
            aria-label="Unlock controls"
            title="Unlock controls"
            className={`absolute right-8 top-6 flex h-11 w-11 items-center justify-center rounded-full bg-scrim/70 transition-opacity duration-controls ease-snap ${showControls ? "opacity-100" : "pointer-events-none opacity-0"}`}
          >
            <Icon name="lock" size={24} />
          </button>
        </div>
      )}

      {(!stream || !duration) && (
        <LogoLoader
          label={stream ? "Loading video" : "Connecting"}
          step={stream ? 1 : 0}
          title={anime.title}
          subtitle={episodeName(anime, episode)}
          image={anime.banner_url ?? anime.cover_url}
          preview={anime.cover_url}
          percent={ready}
          onCancel={leave}
        />
      )}

      {stats && (
        <div className="absolute left-8 top-24 rounded-m bg-scrim/80 px-4 py-3 text-caption tabular-nums leading-6">
          <div>Engine: libmpv (native hardware decode)</div>
          <div>Resolution: {videoSize.w} × {videoSize.h}</div>
          <div>Start: source {((timing.current.stream - timing.current.begin) / 1000).toFixed(1)} s, first picture {((timing.current.loaded - timing.current.stream) / 1000).toFixed(1)} s</div>
          <div>Buffered to: {clock(buffered)}</div>
          <div>Speed: {speed}x · Volume: {Math.round(prefs.volume * 100)}%</div>
          <div>Fit: {prefs.fit}</div>
        </div>
      )}

      {toast && <div className="absolute left-1/2 top-24 -translate-x-1/2 rounded-m bg-scrim/80 px-4 py-2.5 text-body" role="status">{toast}</div>}

      {skipAction && (
        <button
          key={skipAction.label}
          onClick={(e) => { e.stopPropagation(); skipAction.run(); }}
          className={`absolute right-12 flex h-12 items-center gap-2 rounded-m border border-text/70 bg-scrim/70 px-6 text-body-l font-semibold transition-all duration-fast ease-snap hover:bg-text hover:text-bg active:scale-[0.97] ${showControls ? "bottom-40" : "bottom-16"}`}
        >
          {skipAction.label} <Icon name="next" size={16} />
        </button>
      )}

      <div className={`absolute inset-x-8 bottom-5 ${fade}`} onClick={(e) => e.stopPropagation()}>
        <div className="flex items-center gap-3.5 text-body">
          <span className="w-14 tabular-nums">{clock(time)}</span>
          <div
            role="slider"
            aria-label="Seek"
            aria-valuemin={0}
            aria-valuemax={Math.round(duration)}
            aria-valuenow={Math.round(time)}
            className="flex h-9 flex-1 cursor-pointer items-center"
            onPointerDown={(e) => {
              const to = targetFromPointer(e);
              if (to === null) return;
              e.currentTarget.setPointerCapture(e.pointerId);
              scrubbing.current = true;
              pendingSeek.current = to;
              setTime(to);
            }}
            onPointerMove={(e) => {
              if (!scrubbing.current || e.buttons !== 1) return;
              const to = targetFromPointer(e);
              if (to === null) return;
              pendingSeek.current = to;
              setTime(to);
            }}
            onPointerUp={(e) => {
              if (!scrubbing.current) return;
              const to = targetFromPointer(e) ?? pendingSeek.current;
              scrubbing.current = false;
              pendingSeek.current = null;
              if (to !== null) seekTo(to);
            }}
            onPointerCancel={() => {
              scrubbing.current = false;
              pendingSeek.current = null;
            }}
          >
            <div className="flex h-[5px] w-full gap-[3px]">
              {parts.map((part) => (
                <div key={part.start} className="relative h-full overflow-hidden rounded-bar bg-track-player" style={{ flex: `${part.end - part.start} 0 0` }}>
                  <div className="absolute inset-y-0 left-0 bg-white/60 transition-[width] duration-150" style={{ width: `${Math.max(0, Math.min(1, (buffered - part.start) / (part.end - part.start))) * 100}%` }} />
                  <div className="relative h-full bg-accent" style={{ width: `${Math.max(0, Math.min(1, (time - part.start) / (part.end - part.start))) * 100}%` }} />
                </div>
              ))}
            </div>
          </div>
          <span className="w-14 text-right tabular-nums">{clock(duration)}</span>
          <span className="rounded-s bg-field px-2 py-1 text-caption font-semibold">{isCinema(anime) ? episodeName(anime, episode) : `EP ${episode}${total ? ` / ${total}` : ""}`}</span>
        </div>

        <div className="relative mt-1.5 flex items-center justify-between">
          <div className="pointer-events-none absolute inset-x-0 mx-auto hidden w-[32%] min-w-0 text-center min-[1200px]:block">
            <div className="truncate font-display text-section font-semibold" title={anime.title}>{anime.title}</div>
            {anime.format !== "MOVIE" && (
              <div className="truncate text-body-l text-text-soft">
                {episodeName(anime, episode)}
                {episodeTitle ? ` · ${episodeTitle}` : ""}
              </div>
            )}
          </div>
          <div className="flex items-center gap-1">
            <ControlButton icon={playing ? "pause" : "play"} label={playing ? "Pause" : "Play"} onClick={toggle} size={30} />
            <ControlButton icon="replay" label="Back 10 seconds" onClick={() => seekBy(-10)} />
            <ControlButton icon="forward" label="Forward 10 seconds" onClick={() => seekBy(10)} />
            {prevEp !== null && <ControlButton icon="skipPrev" label="Previous episode" onClick={() => void playEpisode(prevEp)} />}
            {nextEp !== null && <ControlButton icon="next" label="Next episode" onClick={() => void playEpisode(nextEp)} />}
            <div className="ml-2 flex items-center gap-1">
              <ControlButton icon={muted || prefs.volume === 0 ? "volumeMute" : "volume"} label={muted ? "Unmute" : "Mute"} onClick={toggleMute} />
              <Slider label="Volume" value={muted ? 0 : prefs.volume} onChange={(v) => applyVolume(v)} className="w-24" />
            </div>
          </div>

          <div className="flex items-center gap-1">
            <div className="relative">
              <ControlButton icon="episodes" label="Episodes" active={menu === "episodes"} onClick={() => openMenu("episodes")} />
              {menu === "episodes" && (
                <Popover width={420}>
                  <PopoverTitle>Episodes</PopoverTitle>
                  {(details.data?.episode_list ?? []).filter((e) => e.aired).map((e) => (
                    <button key={e.number} onClick={() => void playEpisode(e.number)} className="flex w-full items-center gap-3.5 px-4 py-2 text-left hover:bg-selected">
                      <div className="relative aspect-video w-28 flex-none overflow-hidden rounded-s" style={{ background: posterGradient(anime) }}>
                        {(e.thumb_url ?? anime.banner_url ?? anime.cover_url) && <BlurImg src={(e.thumb_url ?? anime.banner_url ?? anime.cover_url)!} preview={anime.cover_url} lazy className="h-full w-full object-cover" />}
                        <span className="absolute bottom-1 left-1 rounded-bar bg-scrim/75 px-1.5 text-caption font-semibold">{episodeShort(anime, e.number)}</span>
                        {e.duration_min && <span className="absolute bottom-1 right-1 rounded-bar bg-scrim/75 px-1.5 text-caption">{e.duration_min}:00</span>}
                      </div>
                      <span className={`line-clamp-2 font-semibold ${e.number === episode ? "text-accent" : ""}`}>{e.title ?? episodeName(anime, e.number)}</span>
                    </button>
                  ))}
                  {details.loading && !details.data && <p className="px-4 py-3 text-text-muted">Loading</p>}
                </Popover>
              )}
            </div>

            <ControlButton icon="subtitles" label={subsOn ? "Hide subtitles" : "Show subtitles"} active={!subsOn} onClick={toggleSubs} />

            <div className="relative">
              <ControlButton icon="audio" label="Audio" active={menu === "audio"} onClick={() => openMenu("audio")} />
              {menu === "audio" && (
                <Popover width={300}>
                  <PopoverTitle>Audio Track</PopoverTitle>
                  {audioTracks.length > 0 ? (
                    audioTracks.map((t) => (
                      <Row
                        key={t.id}
                        label={langLabel(t.lang, t.title, t.id) + (t["demux-channel-count"] === 6 ? " · 5.1" : t["demux-channel-count"] === 8 ? " · 7.1" : "")}
                        checked={t.id === audioId}
                        onClick={() => pickAudio(t, true)}
                      />
                    ))
                  ) : (
                    <Row label="Original audio" checked />
                  )}
                  <div className="mt-1 border-t border-divider px-4 py-2.5">
                    <div className="flex justify-between text-text-muted">
                      <span>Volume Boost</span>
                      <span>{boost === 0 ? "Off" : `${Math.round((1 + boost * 0.5) * 100)}%`}</span>
                    </div>
                    <Slider label="Volume boost" value={boost} onChange={applyBoost} />
                  </div>
                </Popover>
              )}
            </div>

            <div className="relative">
              <ControlButton icon="cog" label="Settings" active={menu === "settings"} onClick={() => openMenu("settings")} />
              {menu === "settings" && (
                <Popover>
                  {sub === null && (
                    <>
                      <Choice<Fit>
                        label="Video Fit"
                        value={prefs.fit}
                        onChange={applyFit}
                        items={[{ id: "contain", label: "Contain" }, { id: "cover", label: "Cover" }, { id: "fill", label: "Fill" }]}
                      />
                      <div className="my-1 border-t border-divider" />
                      <Row icon="browse" label="Quality" value={quality} more onClick={() => setSub("quality")} />
                      {isHls && subRelease && dubRelease && (
                        <Choice<"Sub" | "Dub">
                          label="Language"
                          value={audioMode}
                          onChange={switchAudioMode}
                          items={[{ id: "Sub", label: "Sub" }, { id: "Dub", label: "Dub" }]}
                        />
                      )}
                      <Row icon="play" label="Speed" value={speed === 1 ? "Normal" : `${speed}x`} more onClick={() => setSub("speed")} />
                      <Row icon="subtitles" label="Subtitles" value={subTracks.length === 0 ? "None" : subsOn ? "On" : "Off"} more onClick={() => setSub("subs")} />
                      <div className="my-1 border-t border-divider" />
                      <Switch label="Auto next episode" on={prefs.autoNext} onChange={(autoNext) => setPrefs({ autoNext })} />
                      <Switch label="Auto skip intro" on={prefs.autoSkipIntro} onChange={(autoSkipIntro) => setPrefs({ autoSkipIntro })} />
                      <Switch label="Auto skip outro" on={prefs.autoSkipOutro} onChange={(autoSkipOutro) => setPrefs({ autoSkipOutro })} />
                    </>
                  )}
                  {sub === "speed" && (
                    <>
                      <PopoverTitle onBack={() => setSub(null)}>Speed</PopoverTitle>
                      {SPEEDS.map((s) => (
                        <Row
                          key={s}
                          label={s === 1 ? "Normal" : `${s}x`}
                          checked={s === speed}
                          onClick={() => { setSpeed(s); if (mpvReady.current) void setProperty("speed", s).catch(() => {}); }}
                        />
                      ))}
                    </>
                  )}
                  {sub === "subs" && (
                    <>
                      <PopoverTitle onBack={() => setSub(null)}>Subtitles</PopoverTitle>
                      <Row label="Off" checked={!subsOn || subTracks.length === 0} onClick={() => pickSub(null, true)} />
                      {subTracks.map((t) => (
                        <Row key={t.id} label={langLabel(t.lang, t.title, t.id)} checked={subsOn && t.id === subId} onClick={() => pickSub(t, true)} />
                      ))}
                      {subTracks.length === 0 && <p className="px-4 py-2 text-caption text-text-muted">This video has no subtitles the player can show</p>}
                      <div className="my-1 border-t border-divider" />
                      <Choice<SubSize>
                        label="Size"
                        value={prefs.subSize}
                        onChange={(subSize) => setPrefs({ subSize })}
                        items={[{ id: "small", label: "S" }, { id: "medium", label: "M" }, { id: "large", label: "L" }]}
                      />
                      <Choice<SubStyle>
                        label="Style"
                        value={prefs.subStyle}
                        onChange={(subStyle) => setPrefs({ subStyle })}
                        items={[{ id: "outline", label: "Outline" }, { id: "box", label: "Box" }]}
                      />
                      <div className="my-1 border-t border-divider" />
                      <div className="px-4 py-2">
                        <div className="mb-2 flex items-center justify-between text-caption text-text-muted">
                          <span>Timing</span>
                          <span className="tabular-nums">{subDelay > 0 ? "+" : ""}{subDelay.toFixed(2)}s</span>
                        </div>
                        <div className="flex items-center justify-between gap-2">
                          <Button variant="secondary" className="h-8 px-3 text-caption" onClick={() => nudgeSubDelay(-0.25)}>-0.25s</Button>
                          <Button variant="secondary" className="h-8 px-3 text-caption" onClick={resetSubDelay}>Reset</Button>
                          <Button variant="secondary" className="h-8 px-3 text-caption" onClick={() => nudgeSubDelay(0.25)}>+0.25s</Button>
                        </div>
                      </div>
                    </>
                  )}
                  {sub === "quality" && (
                    <>
                      <PopoverTitle onBack={() => setSub(null)}>Quality</PopoverTitle>
                      {videoTracks.length > 1 ? (
                        <>
                          <Row label="Auto" checked={videoId === "auto"} onClick={() => pickQuality("auto")} />
                          {videoTracks.map((t) => {
                            const label = (t["demux-h"] ?? 0) > 0 ? `${t["demux-h"]}p` : `Track ${t.id}`;
                            return <Row key={t.id} label={label} checked={videoId === t.id} onClick={() => pickQuality(t.id, label)} />;
                          })}
                        </>
                      ) : (
                        <>
                          {isCinema(anime) && (
                            <Row
                              label="Auto"
                              value={isAuto(anime, episode) ? quality : undefined}
                              checked={isAuto(anime, episode)}
                              onClick={() => {
                                save();
                                autoState.failed = new Set();
                                autoState.manual = false;
                                nav.replace({ name: "player", anime, episode, input: "" });
                              }}
                            />
                          )}
                          {directCandidates.filter((c) => c.quality !== "Auto").filter((c, i, all) => all.findIndex((o) => (o.quality || o.label) === (c.quality || c.label)) === i).map((c) => (
                            <Row
                              key={c.magnet}
                              label={c.quality || c.label}
                              checked={!isAuto(anime, episode) && (c.quality || c.label) === (activeRelease?.quality || activeRelease?.label)}
                              onClick={() => {
                                autoState.manual = true;
                                void api.setSetting("quality_pref", c.quality || c.label).catch(() => {});
                                save();
                                nav.replace({ name: "player", anime, episode, input: c.magnet });
                              }}
                            />
                          ))}
                          {directCandidates.length === 0 && <p className="px-4 py-2 text-caption text-text-muted">Only one quality is available for this stream</p>}
                        </>
                      )}
                    </>
                  )}
                </Popover>
              )}
            </div>

            <div className="relative">
              <ControlButton icon="more" label="More options" active={menu === "more"} onClick={() => openMenu("more")} />
              {menu === "more" && (
                <Popover width={320}>
                  {sub === "keys" ? (
                    <>
                      <PopoverTitle onBack={() => setSub(null)}>Keyboard Shortcuts</PopoverTitle>
                      {SHORTCUTS.map(([label, key]) => <Row key={label} label={label} hint={key} />)}
                    </>
                  ) : (
                    <>
                      <PopoverTitle>More Options</PopoverTitle>
                      <Row icon="stats" label="Video Stats" hint="D" onClick={() => { setStats((s) => !s); setMenu(null); }} />
                      <Row icon="camera" label="Screenshot" hint="S" onClick={() => { setMenu(null); takeScreenshot(); }} />
                      <Row icon="keyboard" label="Keyboard Shortcuts" onClick={() => setSub("keys")} more />
                    </>
                  )}
                </Popover>
              )}
            </div>

            <ControlButton icon="fullscreen" label={isFullscreen ? "Exit full screen" : "Full screen"} onClick={fullscreen} />
          </div>
        </div>
      </div>
    </div>
  );
}
