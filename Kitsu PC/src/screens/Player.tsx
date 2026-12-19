import { listen } from "@tauri-apps/api/event";
import Hls from "hls.js";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { api, toCoreError } from "../api";
import { Icon } from "../components/Icon";
import { ControlButton, Popover, PopoverTitle, Row, Slider, Switch, Choice } from "../components/player/parts";
import { savedMirror, saveMirror } from "../mirror";
import { LogoLoader } from "../components/LogoLoader";
import { Button, ErrorLine } from "../components/ui";
import { byCodec, CodecSelect, getCodec, useCodec } from "../codec";
import { useAsync } from "../hooks";
import { autoOrder, autoState, isAuto, clock, episodeName, episodeShort, isCinema, mirrors, posterGradient } from "../lib";
import { useNav } from "../nav";
import type { AnimeSummary, Candidate, CoreError, SkipTimes, StreamHandle } from "../types";
import { usePlayerPrefs, type Fit, type SubSize, type SubStyle } from "./playerPrefs";

const SPEEDS = [0.5, 0.75, 1, 1.25, 1.5, 2];
const SAVE_EVERY_MS = 5000;
const HIDE_AFTER_MS = 3000;

const SHORTCUTS: [string, string][] = [
  ["Play or pause", "Space"], ["Back 10 seconds", "←"], ["Forward 10 seconds", "→"], ["Volume up", "↑"],
  ["Volume down", "↓"], ["Mute", "M"], ["Full screen", "F"], ["Video stats", "D"], ["Screenshot", "S"],
  ["Picture-in-picture", "I"], ["Leave player", "Esc"],
];

type Menu = "episodes" | "audio" | "settings" | "more" | null;

type Sub = "speed" | "mirror" | "quality" | "subs" | "sync" | "keys" | null;

interface Props {
  anime: AnimeSummary;
  episode: number;
  input: string;
}

const SUB_PX: Record<SubSize, number> = { small: 22, medium: 28, large: 36 };

/** Subtitle text with a dark outline, or on a dark box. `<i>` marks italics. */
function SubLines({ lines, size, look }: { lines: { text: string }[]; size: SubSize; look: SubStyle }) {
  const style =
    look === "outline"
      ? { fontSize: SUB_PX[size], WebkitTextStroke: `${Math.round(SUB_PX[size] / 6)}px black`, paintOrder: "stroke fill" as const }
      : { fontSize: SUB_PX[size] };
  return (
    <>
      {lines.map((l, i) => (
        <span
          key={i}
          style={style}
          className={`whitespace-pre-line text-center font-semibold leading-snug ${look === "box" ? "rounded-s bg-scrim/75 px-3 py-1" : ""}`}
        >
          {l.text.split(/(<\/?i>)/).reduce<{ italic: boolean; out: React.ReactNode[] }>(
            (acc, part, n) => {
              if (part === "<i>") acc.italic = true;
              else if (part === "</i>") acc.italic = false;
              else if (part) acc.out.push(acc.italic ? <i key={n}>{part}</i> : part);
              return acc;
            },
            { italic: false, out: [] },
          ).out}
        </span>
      ))}
    </>
  );
}

const isEnglishTrack = (t: { language?: string; label?: string }) =>
  (t.language ?? "").toLowerCase().startsWith("en") || (t.label ?? "").toLowerCase().includes("english");
/** Only the English tracks when the file has any, so a Hindi + English release shows just English. */
const englishOnly = <T extends { language?: string; label?: string }>(list: T[]): T[] => {
  const eng = list.filter(isEnglishTrack);
  return eng.length > 0 ? eng : list;
};

interface AudioTrackLike { label: string; language: string; enabled: boolean }

export function Player({ anime, episode, input: given }: Props) {
  const input = useMemo(() => given || (isCinema(anime) ? "" : savedMirror(anime.id, episode)), [anime, episode, given]);
  const nav = useNav();
  const video = useRef<HTMLVideoElement>(null);
  const handle = useRef<StreamHandle | null>(null);
  const root = useRef<HTMLDivElement>(null);
  const hideTimer = useRef<number>(0);
  const toastTimer = useRef<number>(0);
  const audioCtx = useRef<AudioContext | null>(null);
  const gain = useRef<GainNode | null>(null);
  const converting = useRef(false);
  const hlsRef = useRef<Hls | null>(null);
  const hlsLevelRef = useRef(-1);
  const activeInput = useRef(input);
  const skipped = useRef({ intro: false, outro: false });
  const advanced = useRef(false);
  const showSubsRef = useRef<(on: boolean, only?: TextTrack) => void>(() => {});

  const [prefs, setPrefs] = usePlayerPrefs();
  const [stream, setStream] = useState<StreamHandle | null>(null);
  const timing = useRef({ begin: performance.now(), stream: 0, loaded: 0 });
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
  const [subTrack, setSubTrack] = useState<TextTrack | null>(null);
  const [lines, setLines] = useState<{ text: string; top: boolean }[]>([]);
  const [showControls, setShowControls] = useState(true);
  // Locked: the controls and keys do nothing until the lock is clicked.
  const [locked, setLocked] = useState(false);
  const lockedRef = useRef(false);
  lockedRef.current = locked;
  const [nextEp, setNextEp] = useState<number | null>(null);
  const [menu, setMenu] = useState<Menu>(null);
  const [sub, setSub] = useState<Sub>(null);
  const [stats, setStats] = useState(false);
  const [, tick] = useState(0);
  const [toast, setToast] = useState<string | null>(null);
  const [mirrorList, setMirrorList] = useState<Candidate[] | null>(null);
  const mirrorRef = useRef<Candidate[] | null>(null);
  mirrorRef.current = mirrorList;
  const [hlsLevels, setHlsLevels] = useState<{ index: number; label: string }[]>([]);
  const [hlsLevel, setHlsLevel] = useState(-1);
  const [activeHlsLevel, setActiveHlsLevel] = useState(-1);
  const [fileAudioTracks, setFileAudioTracks] = useState<{ index: number; language: string; label: string }[]>([]);
  const [audioIdx, setAudioIdx] = useState(0);
  const audioIdxRef = useRef(0);
  const [codec, setCodec] = useCodec();

  const details = useAsync(() => api.details(anime.id), [anime.id]);
  // The name of this episode, when the details know it.
  const episodeTitle = details.data?.episode_list.find((e) => e.number === episode)?.title ?? null;
  const malId = details.data?.mal_id ?? null;
  const [aniSkip, setSkip] = useState<SkipTimes>({ intro: null, outro: null });
  // Chapters inside the file ("Opening", "Ending") are exact for this video, so they win over AniSkip.
  const [fileSkip, setFileSkip] = useState<SkipTimes>({ intro: null, outro: null });
  const skip: SkipTimes = { intro: fileSkip.intro ?? aniSkip.intro, outro: fileSkip.outro ?? aniSkip.outro };
  // Opening and ending times come from AniSkip. A show with no data gets no skip buttons.
  // It is asked again once the video length is known, so AniSkip can match the cut being played.
  const length = Math.round(duration);
  useEffect(() => {
    if (!length) setSkip({ intro: null, outro: null });
    if (malId === null) return;
    let live = true;
    api.skipTimes(malId, episode, length).then((t) => live && setSkip(t), () => {});
    return () => { live = false; };
  }, [malId, episode, length]);
  useEffect(() => {
    setFileSkip({ intro: null, outro: null });
    if (!stream || !length) return;
    let live = true;
    let tries = 0;
    // The subtitle scan keeps reading the file, so ask again until both songs are found (the ending is far in).
    const look = () =>
      api.fileSkipTimes(stream.stream_id).then(
        (t) => {
          if (!live) return;
          setFileSkip(t);
          if ((t.intro && t.outro) || ++tries >= 15) clearInterval(timer);
        },
        () => {},
      );
    const timer = setInterval(look, 10_000);
    void look();
    return () => { live = false; clearInterval(timer); };
  }, [stream, length]);
  // Series from the movie catalog have uneven season lengths, so the next episode comes from the list.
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

  const say = useCallback((text: string, ms = 2000) => {
    setToast(text);
    clearTimeout(toastTimer.current);
    toastTimer.current = window.setTimeout(() => setToast(null), ms);
  }, []);

  // Some releases use sound formats (AC3, EAC3, DTS) a browser cannot decode. The core then converts the sound
  // with ffmpeg. That stream has no length of its own, so the video element is made to report the real
  // time and length, and a seek outside what is loaded restarts the stream at that time.
  const converted = useRef<{ url: string; duration: number; skew: number; offset: number; reload: (at: number, play: boolean) => Promise<void> } | null>(null);
  // The sound timing chosen for a title is kept and applied every time it plays.
  const syncKey = `sync-${anime.id}`;
  const savedDelay = Number(localStorage.getItem(syncKey)) || 0;
  const delayRef = useRef(savedDelay);
  // Subtitles show exactly as the streaming source gives them, with no timing shift.
  const subShift = useRef(0);
  const [delayMs, setDelayMs] = useState(savedDelay);
  const convert = useCallback(async () => {
    const v = video.current;
    if (!v || !stream || converted.current || converting.current) return;
    const sid = stream.stream_id;
    converting.current = true;
    say("Converting the sound for this release", 4000);
    try {
      const fb = await api.audioFallback(sid);
      if (handle.current?.stream_id !== sid || !video.current) return;
      const el = video.current;
      const state = { url: fb.url, duration: fb.duration, skew: fb.skew_ms, offset: 0, reload: (async () => {}) as (at: number, play: boolean) => Promise<void> };
      const realTime = Object.getOwnPropertyDescriptor(HTMLMediaElement.prototype, "currentTime")!;
      // The stream can only begin on a picture keyframe, so ask where that is and count time from there.
      let loadId = 0;
      const load = async (at: number, keepPlaying: boolean) => {
        const id = ++loadId;
        const from = await api.audioStart(sid, at).catch(() => at);
        if (id !== loadId || handle.current?.stream_id !== sid || !video.current) return;
        state.offset = from;
        video.current.src = `${state.url}?start=${from}&delay=${delayRef.current + state.skew}&audio=${audioIdxRef.current}`;
        if (keepPlaying) void video.current.play().catch(() => {});
      };
      Object.defineProperty(el, "currentTime", {
        configurable: true,
        get: () => (realTime.get!.call(el) as number) + state.offset,
        set: (t: number) => {
          const rel = t - state.offset;
          const loaded = el.buffered.length ? el.buffered.end(el.buffered.length - 1) : 0;
          if (rel >= 0 && rel < loaded - 1) realTime.set!.call(el, rel);
          else void load(Math.max(0, Math.min(state.duration - 1, t)), !el.paused);
        },
      });
      Object.defineProperty(el, "duration", { configurable: true, get: () => state.duration });
      state.reload = load;
      converted.current = state;
      void load(el.currentTime, true);
    } catch (e) {
      say((e as { message?: string })?.message ?? "Could not convert the sound. Try another mirror", 7000);
    } finally {
      converting.current = false;
    }
  }, [stream, say]);

  // Moves the sound earlier or later against the picture. The core converts the sound again with the new timing.
  const nudgeSound = useCallback(async (by: number) => {
    const next = Math.max(-1000, Math.min(1000, delayRef.current + by));
    delayRef.current = next;
    setDelayMs(next);
    localStorage.setItem(syncKey, String(next));
    const v = video.current;
    if (!v) return;
    if (!converted.current) await convert();
    else void converted.current.reload(v.currentTime, !v.paused);
  }, [convert, syncKey]);

  const pickAudioTrack = useCallback(async (index: number, label?: string) => {
    audioIdxRef.current = index;
    setAudioIdx(index);
    if (label) say(`Audio: ${label}`);
    const v = video.current;
    if (!v) return;
    if (!converted.current) await convert();
    else void converted.current.reload(v.currentTime, !v.paused);
  }, [convert, say]);

  useEffect(() => {
    audioIdxRef.current = 0;
    setAudioIdx(0);
    setFileAudioTracks([]);
    if (!stream || stream.url.includes(".m3u8") || isCinema(anime)) return;
    let live = true;
    api.audioTracks(stream.stream_id).then((list) => {
      if (!live || list.length === 0) return;
      setFileAudioTracks(list);
    }, () => {});
    return () => { live = false; };
  }, [stream]);

  // Once something plays, the title joins the Watching list so it shows under "Last watched".
  const listed = useRef(false);
  useEffect(() => {
    if (playing && !listed.current) {
      listed.current = true;
      api.startWatching(anime).catch(() => {});
    }
  }, [playing, anime]);

  // Discord: show what is playing, with the time it has been going, and clear it when the player closes.
  useEffect(() => {
    if (!stream) return;
    let live = true;
    void api.getSetting("discord_presence").then((on) => {
      if (!live || on === "off") return;
      const v = video.current;
      const label = episodeName(anime, episode);
      if (playing && v) api.setPresence(anime.title, label, anime.cover_url, Math.floor(Date.now() / 1000 - v.currentTime)).catch(() => {});
      else if (!playing && v?.duration) api.setPresence(anime.title, `${label} (paused)`, anime.cover_url, null).catch(() => {});
    }, () => {});
    return () => {
      live = false;
    };
  }, [playing, stream, anime, episode]);
  useEffect(() => () => void api.clearPresence().catch(() => {}), []);

  // Pause and clear Discord presence when the user closes to the tray.
  useEffect(() => {
    const off = listen("kitsu://hide-to-tray", () => {
      video.current?.pause();
      void api.clearPresence().catch(() => {});
    });
    return () => {
      void off.then((f) => f());
    };
  }, []);

  // Keep video volume synced if saved preferences load after loadedmetadata.
  useEffect(() => {
    if (video.current) video.current.volume = prefs.volume;
  }, [prefs.volume, stream]);

  // Attach hls.js when playing an HLS (.m3u8) stream in WebView2/Chromium.
  useEffect(() => {
    const v = video.current;
    if (!stream || !v || !stream.url.includes(".m3u8")) return;
    if (Hls.isSupported()) {
      const hls = new Hls({
        lowLatencyMode: false,
        capLevelToPlayerSize: false,
        abrEwmaDefaultEstimate: 10_000_000,
        maxBufferLength: 30,
        maxMaxBufferLength: 60,
        playlistLoadPolicy: {
          default: {
            maxTimeToFirstByteMs: 60_000,
            maxLoadTimeMs: 60_000,
            timeoutRetry: { maxNumRetry: 2, retryDelayMs: 1000, maxRetryDelayMs: 4000 },
            errorRetry: { maxNumRetry: 3, retryDelayMs: 1000, maxRetryDelayMs: 4000 },
          },
        },
      });
      hlsRef.current = hls;
      hlsLevelRef.current = -1;
      hls.loadSource(stream.url);
      hls.attachMedia(v);
      hls.on(Hls.Events.MANIFEST_PARSED, () => {
        const seen = new Set<string>();
        const levels = hls.levels
          .map((lv, index) => {
            const w = lv.width || 0;
            const h = lv.height || 0;
            const label =
              w >= 3200 || h >= 2000 ? "2160p" :
              w >= 2400 || h >= 1400 ? "1440p" :
              w >= 1800 || h >= 1000 ? "1080p" :
              w >= 1200 || h >= 700 ? "720p" :
              w >= 800 || h >= 480 ? "480p" :
              w >= 600 || h >= 360 ? "360p" :
              h > 0 ? `${h}p` :
              lv.bitrate ? `${Math.round(lv.bitrate / 1000)}k` : `Level ${index + 1}`;
            return { index, label, rank: Math.max(w, h), bitrate: lv.bitrate || 0 };
          })
          .sort((a, b) => (b.rank - a.rank) || (b.bitrate - a.bitrate))
          .filter((lv) => {
            if (seen.has(lv.label)) return false;
            seen.add(lv.label);
            return true;
          })
          .map(({ index, label }) => ({ index, label }));
        setHlsLevels(levels);
        setHlsLevel(-1);
      });
      hls.on(Hls.Events.LEVEL_SWITCHED, (_ev, data) => {
        setActiveHlsLevel(data.level);
      });
      hls.on(Hls.Events.ERROR, (_ev, data) => {
        if (!data.fatal) return;
        if (data.type === Hls.ErrorTypes.NETWORK_ERROR) {
          hls.startLoad();
          if (hlsLevelRef.current >= 0) {
            hls.currentLevel = hlsLevelRef.current;
            hls.loadLevel = hlsLevelRef.current;
          }
        } else if (data.type === Hls.ErrorTypes.MEDIA_ERROR) {
          hls.recoverMediaError();
          if (hlsLevelRef.current >= 0) {
            hls.currentLevel = hlsLevelRef.current;
            hls.loadLevel = hlsLevelRef.current;
          }
        } else {
          setError({ kind: "Network", message: "Stream playback failed. Try another server." });
        }
      });
      return () => {
        hlsRef.current = null;
        hlsLevelRef.current = -1;
        hls.destroy();
        setHlsLevels([]);
        setHlsLevel(-1);
        setActiveHlsLevel(-1);
      };
    }
    if (v.canPlayType("application/vnd.apple.mpegurl")) {
      v.src = stream.url;
    }
  }, [stream]);

  // A new stream is a new video: drop the time/length overrides and audio boost graph of the old one.
  useEffect(() => {
    if (!stream) return;
    return () => {
      const v = video.current;
      if (v && converted.current) {
        delete (v as { currentTime?: number }).currentTime;
        delete (v as { duration?: number }).duration;
      }
      converted.current = null;
      converting.current = false;
      if (audioCtx.current) {
        void audioCtx.current.close().catch(() => {});
        audioCtx.current = null;
        gain.current = null;
      }
    };
  }, [stream]);

  // Silent video: the picture plays but the sound could not be decoded. Checked twice, 5 seconds apart, while the
  // video really plays, so a short stall or a seek is not mistaken for missing sound.
  useEffect(() => {
    // Movies and TV just stream as they are: no automatic sound conversion, so the picture never restarts or drifts.
    if (!playing || converted.current || isCinema(anime)) return;
    const silent = () => {
      const v = video.current as (HTMLVideoElement & { webkitAudioDecodedByteCount?: number }) | null;
      return !!v && !v.paused && !v.seeking && v.readyState >= 3 && v.currentTime > 2 && v.webkitAudioDecodedByteCount === 0;
    };
    let second = 0;
    const first = window.setTimeout(() => {
      if (!silent()) return;
      second = window.setTimeout(() => silent() && void convert(), 5000);
    }, 6000);
    return () => {
      clearTimeout(first);
      clearTimeout(second);
    };
  }, [playing, stream, convert, anime]);
  useEffect(() => () => clearTimeout(toastTimer.current), []);

  // Open the stream through the core. If no source was passed (anime direct play), resolve the first server automatically.
  useEffect(() => {
    let live = true;
    setError(null);
    setStream(null);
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
      if (input) {
        try {
          h = await tryOpen(input);
        } catch (e) {
          lastErr = e;
        }
      }
      if (!h && live) {
        const list = await api.releases(anime, episode);
        if (!live) return;
        setMirrorList(list);
        const ordered = isCinema(anime) ? autoOrder(list).filter((c) => !autoState.failed.has(c.magnet)) : list;
        const candidates = ordered.filter((c) => !tried.has(c.magnet)).slice(0, isCinema(anime) ? 8 : 6);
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
      if (!live) {
        if (h) void api.closeStream(h.stream_id);
        return;
      }
      if (!h) {
        setError(toCoreError(lastErr ?? { kind: "NotFound", message: "No working stream found" }));
        return;
      }
      handle.current = h;
      timing.current.stream = performance.now();
      setStream(h);
    })().catch((e) => live && setError(toCoreError(e)));
    if (!isCinema(anime)) api.nextEpisode(episode, anime.episodes).then((n) => live && setNextEp(n), () => {});
    return () => {
      live = false;
      if (handle.current) void api.closeStream(handle.current.stream_id);
      handle.current = null;
    };
  }, [anime, episode, input, attempt]);

  // Subtitles inside the mkv are read by the core. They are added to the video as the scan finds them.
  useEffect(() => {
    if (!stream) return;
    const id = stream.stream_id;
    const made = new Map<number, { track: TextTrack; count: number }>();
    let live = true;
    let timer = 0;
    let chose = false;
    let fastUntil = 0;

    const pollBody = async () => {
      const v = video.current;
      if (!v) return void (timer = window.setTimeout(poll, 500));
      try {
        const found = await api.subtitleTracks(id);
        for (const t of found) {
          if (made.has(t.id)) continue;
          const track = v.addTextTrack("subtitles", t.name, t.language);
          track.mode = "hidden";
          made.set(t.id, { track, count: 0 });
        }
        // With no tracks yet, a read of any track still says whether the scan has finished.
        let done = made.size > 0 || (await api.subtitleCues(id, 0, 0)).done;
        for (const [trackId, entry] of made) {
          const page = await api.subtitleCues(id, trackId, entry.count);
          for (const c of page.cues) {
            try {
              const cue = new VTTCue(c.start, c.end > c.start ? c.end : c.start + 2, c.text);
              cue.id = c.top ? "top" : "";
              entry.track.addCue(cue);
            } catch { /* a cue the browser refuses is skipped */ }
          }
          entry.count += page.cues.length;
          if (!page.done) done = false;
        }
        if (!live) return;
        if (made.size > 0 && !chose) {
          chose = true;
          const wanted = (await api.getSetting("subtitle_language").catch(() => null))?.toLowerCase() || "en";
          const list = [...made.values()].map((m) => m.track);
          const names: Record<string, string> = { en: "english", ja: "japanese", es: "spanish", pt: "portuguese", fr: "french", de: "german", it: "italian", ar: "arabic" };
          // Some files label every track "und", so the track name is checked too.
          const pick =
            list.find((t) => t.language.toLowerCase().startsWith(wanted)) ??
            list.find((t) => t.label.toLowerCase().includes(names[wanted.slice(0, 2)] ?? wanted)) ??
            list[0];
          showSubsRef.current(true, pick);
        }
        tick((n) => n + 1);
        // Right after a jump the lines for the current spot are on their way, so ask often for a while.
        if (!done) timer = window.setTimeout(poll, Date.now() < fastUntil ? 350 : 1500);
      } catch {
        if (live) timer = window.setTimeout(poll, 3000);
      }
    };
    // Only one read runs at a time. Two at once would each add the same lines, and the lines would show twice.
    let busy = false;
    const poll = async () => {
      if (busy) return;
      busy = true;
      clearTimeout(timer);
      try {
        await pollBody();
      } finally {
        busy = false;
      }
    };
    void poll();

    // The scan reads the file front to back, so after a seek or a resume the core is asked to read
    // from where the video is now. Its lines then arrive within moments instead of when the scan gets there.
    let focusTimer = 0;
    const refocus = () => {
      clearTimeout(focusTimer);
      focusTimer = window.setTimeout(() => {
        const v = video.current;
        if (!live || !v || !isFinite(v.currentTime) || v.currentTime < 1) return;
        void api.subtitleFocus(id, v.currentTime).catch(() => {});
        // Pick up the new lines soon rather than at the next slow poll.
        fastUntil = Date.now() + 15000;
        clearTimeout(timer);
        timer = window.setTimeout(poll, 150);
      }, 100);
    };
    const el = video.current;
    el?.addEventListener("seeked", refocus);
    el?.addEventListener("loadedmetadata", refocus);
    return () => {
      live = false;
      clearTimeout(timer);
      clearTimeout(focusTimer);
      el?.removeEventListener("seeked", refocus);
      el?.removeEventListener("loadedmetadata", refocus);
    };
  }, [stream, anime]);

  // In picture-in-picture the page overlay stays behind, so the browser draws the track itself inside the small window.
  const [inPip, setInPip] = useState(false);
  useEffect(() => {
    const v = video.current;
    if (!v) return;
    const enter = () => setInPip(true);
    const leave = () => setInPip(false);
    v.addEventListener("enterpictureinpicture", enter);
    v.addEventListener("leavepictureinpicture", leave);
    return () => {
      v.removeEventListener("enterpictureinpicture", enter);
      v.removeEventListener("leavepictureinpicture", leave);
    };
  }, [stream]);
  useEffect(() => {
    Array.from(video.current?.textTracks ?? []).forEach((t) => {
      t.mode = inPip && subsOn && t === subTrack ? "showing" : "hidden";
    });
  }, [inPip, subsOn, subTrack]);

  // Draw the lines of the chosen track.
  useEffect(() => {
    setLines([]);
    if (!subsOn || !subTrack || inPip) return;
    // Worked out from the video's own time, which stays right when the sound is converted and the stream restarts.
    let last = "";
    const update = () => {
      const t = (video.current?.currentTime ?? 0) - subShift.current / 1000;
      const active = Array.from(subTrack.cues ?? []).filter((c) => c.startTime <= t && t < c.endTime);
      const key = active.map((c) => c.id + (c as VTTCue).text).join("\u0001");
      if (key === last) return;
      last = key;
      setLines(active.map((c) => ({ text: (c as VTTCue).text, top: c.id === "top" })));
    };
    const timer = window.setInterval(update, 120);
    update();
    return () => clearInterval(timer);
  }, [subTrack, subsOn, inPip]);

  const save = useCallback(() => {
    const v = video.current;
    if (!v || !v.duration || !isFinite(v.duration)) return;
    api.saveProgress(anime.id, episode, v.currentTime, v.duration).catch(() => {});
  }, [anime.id, episode]);

  // Save while playing, and once more when leaving.
  useEffect(() => {
    const timer = setInterval(() => !video.current?.paused && save(), SAVE_EVERY_MS);
    return () => {
      clearInterval(timer);
      save();
    };
  }, [save]);

  // Keep the stats panel fresh.
  useEffect(() => {
    if (!stats) return;
    const t = setInterval(() => tick((n) => n + 1), 500);
    return () => clearInterval(t);
  }, [stats]);

  const wake = useCallback(() => {
    setShowControls(true);
    clearTimeout(hideTimer.current);
    hideTimer.current = window.setTimeout(() => !video.current?.paused && setShowControls(false), HIDE_AFTER_MS);
  }, []);
  useEffect(() => () => clearTimeout(hideTimer.current), []);

  const toggle = useCallback(() => {
    const v = video.current;
    if (!v) return;
    void (v.paused ? v.play() : v.pause());
  }, []);

  const seekBy = useCallback((s: number) => {
    const v = video.current;
    if (v) v.currentTime = Math.max(0, Math.min(v.duration || 0, v.currentTime + s));
  }, []);

  const fullscreen = useCallback(() => {
    if (document.fullscreenElement) void document.exitFullscreen();
    else void root.current?.requestFullscreen();
  }, []);

  // Set once the viewer leaves, so a source lookup that finishes late cannot open the player again.
  const gone = useRef(false);
  useEffect(() => {
    gone.current = false;
    return () => { gone.current = true; };
  }, []);
  const leave = useCallback(() => {
    gone.current = true;
    save();
    if (document.fullscreenElement) void document.exitFullscreen();
    nav.back();
  }, [nav, save]);

  /** Opens another episode with its best mirror. Falls back to the details screen when none is found. */
  const playEpisode = useCallback(async (n: number) => {
    save();
    // An episode watched before opens on the mirror used then, with no lookup.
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

  const setVolume = useCallback((v: number) => {
    if (video.current) video.current.volume = v;
    setMuted(false);
    if (video.current) video.current.muted = false;
    setPrefs({ volume: v });
  }, [setPrefs]);

  const toggleMute = useCallback(() => {
    const v = video.current;
    if (!v) return;
    v.muted = !v.muted;
    setMuted(v.muted);
  }, []);

  // Volume boost raises the gain above 100%. The audio graph is built the first time it is needed.
  const applyBoost = (b: number) => {
    setBoost(b);
    const v = video.current;
    if (!v) return;
    if (!gain.current) {
      if (b === 0) return;
      const ctx = new AudioContext();
      audioCtx.current = ctx;
      gain.current = ctx.createGain();
      ctx.createMediaElementSource(v).connect(gain.current).connect(ctx.destination);
    }
    gain.current.gain.value = 1 + b * 2;
  };

  const tracks = () => Array.from(video.current?.textTracks ?? []);
  const audioTracks = (): AudioTrackLike[] => {
    const list = (video.current as unknown as { audioTracks?: ArrayLike<AudioTrackLike> } | null)?.audioTracks;
    return list ? Array.from(list) : [];
  };

  const showSubs = (on: boolean, only?: TextTrack) => {
    const list = tracks();
    // The browser never draws these itself: the cues are drawn by the overlay above the controls.
    list.forEach((t) => (t.mode = "hidden"));
    if (on) setSubTrack(only ?? subTrack ?? list[0] ?? null);
    setSubsOn(on);
  };

  showSubsRef.current = showSubs;

  const toggleSubs = () => {
    if (tracks().length === 0) return say("This video has no subtitles the player can show");
    showSubs(!subsOn);
  };

  const screenshot = async () => {
    const v = video.current;
    if (!v || !v.videoWidth) return;
    try {
      const canvas = document.createElement("canvas");
      canvas.width = v.videoWidth;
      canvas.height = v.videoHeight;
      canvas.getContext("2d")!.drawImage(v, 0, 0);
      const blob = await new Promise<Blob | null>((r) => canvas.toBlob(r, "image/png"));
      if (!blob) throw new Error("empty");
      await navigator.clipboard.write([new ClipboardItem({ "image/png": blob })]);
      say("Screenshot copied");
    } catch {
      say("Could not take a screenshot");
    }
  };

  const pip = async () => {
    try {
      if (document.pictureInPictureElement) await document.exitPictureInPicture();
      else await video.current?.requestPictureInPicture();
    } catch {
      say("Picture-in-picture is not available here");
    }
  };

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
      const vol = (d: number) => setVolume(Math.max(0, Math.min(1, (video.current?.volume ?? 1) + d)));
      const actions: Record<string, () => void> = {
        " ": toggle, k: toggle, ArrowLeft: () => seekBy(-10), ArrowRight: () => seekBy(10),
        ArrowUp: () => vol(0.05), ArrowDown: () => vol(-0.05), m: toggleMute, f: fullscreen,
        d: () => setStats((s) => !s), s: () => void screenshot(), i: () => void pip(),
        Escape: () => (menu ? setMenu(null) : document.fullscreenElement ? void document.exitFullscreen() : leave()),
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
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [toggle, seekBy, fullscreen, leave, wake, menu, setVolume, toggleMute]);

  const openMenu = (m: Exclude<Menu, null>) => {
    setSub(null);
    setMenu((cur) => (cur === m ? null : m));
  };

  // The mirror list is fetched in the background so the menu opens with it ready.
  useEffect(() => {
    let live = true;
    api.releases(anime, episode).then((l) => live && setMirrorList(l), () => {});
    return () => { live = false; };
  }, [anime, episode]);

  const openMirrors = () => {
    setSub("mirror");
    if (!mirrorList) api.releases(anime, episode).then(setMirrorList, () => setMirrorList([]));
  };

  // Some releases carry the right name on the wrong video. The real length of the file is checked against the
  // film's listed running time and a warning is shown when it is far off.
  const expectedMin = useRef<Promise<number | null>>(Promise.resolve(null));
  useEffect(() => {
    if (!isCinema(anime)) return;
    expectedMin.current = api.details(anime.id).then((d) => d.episode_list.find((e) => e.number === episode)?.duration_min ?? null, () => null);
  }, [anime, episode]);
  const lengthChecked = useRef("");
  // Set when the file's length does not match the movie: the viewer is offered another file, never switched on their own.
  const [wrongFile, setWrongFile] = useState(false);
  useEffect(() => setWrongFile(false), [anime.id, episode, stream?.stream_id]);
  const verifyLength = (v: HTMLVideoElement) => {
    if (!isCinema(anime) || !isFinite(v.duration) || v.duration < 120) return;
    const src = activeInput.current;
    if (lengthChecked.current === src) return;
    lengthChecked.current = src ?? "";
    void expectedMin.current.then((exp) => {
      if (!exp || !video.current || activeInput.current !== src) return;
      const actual = v.duration / 60;
      if (Math.abs(actual - exp) / exp <= (anime.format === "MOVIE" ? 0.15 : 0.4)) return;
      setWrongFile(true);
    });
  };

  const onLoaded = () => {
    const v = video.current;
    if (!v || !handle.current) return;
    timing.current.loaded = performance.now();
    verifyLength(v);
    if (activeInput.current && !isCinema(anime)) saveMirror(anime.id, episode, activeInput.current);
    setDuration(v.duration);
    if (v.videoWidth > 0 || v.videoHeight > 0) {
      const w = v.videoWidth;
      const h = v.videoHeight;
      const decoded =
        w >= 3200 || h >= 2000 ? "2160p" :
        w >= 2400 || h >= 1400 ? "1440p" :
        w >= 1800 || h >= 1000 ? "1080p" :
        w >= 1200 || h >= 700 ? "720p" :
        w >= 800 || h >= 480 ? "480p" :
        h > 0 ? `${h}p` : null;
      if (decoded) {
        setHlsLevels((prev) => prev.length === 1 && prev[0].label.startsWith("Level ") ? [{ ...prev[0], label: decoded }] : prev);
      }
    }
    v.volume = prefs.volume;
    v.playbackRate = speed;
    // Subtitles are chosen whether the sound is played directly or converted.
    void api.getSetting("subtitle_language").then((wanted) => {
      const match = wanted ? tracks().find((t) => t.language.toLowerCase().startsWith(wanted.toLowerCase())) : undefined;
      if (match) showSubs(true, match);
      else if (tracks()[0]) showSubs(true);
    }, () => {});
    if (converted.current) return void v.play().catch(() => {});
    if (delayRef.current !== 0) return void convert();
    if (handle.current.resume_s > 0 && handle.current.resume_s < v.duration) {
      v.currentTime = handle.current.resume_s;
    }
    void v.play().catch(() => {});
  };

  const syncBuffered = (v: HTMLVideoElement | null) => {
    if (!v || !v.buffered.length) return setBuffered(0);
    const now = v.currentTime;
    let end = 0;
    for (let i = 0; i < v.buffered.length; i++) {
      if (v.buffered.start(i) <= now + 0.5 && v.buffered.end(i) >= end) {
        end = v.buffered.end(i);
      }
    }
    if (end === 0) end = v.buffered.end(v.buffered.length - 1);
    setBuffered(end);
  };

  const onTime = (t: number) => {
    setTime(t);
    syncBuffered(video.current);
    if (!duration) return;
    if (duration > 30 && t >= duration - 0.5) finish();
    const { intro, outro } = skip;
    if (prefs.autoSkipIntro && intro && !skipped.current.intro && t >= intro.start && t < intro.end - 1) {
      skipped.current.intro = true;
      if (video.current) video.current.currentTime = intro.end;
      say("Skipped intro");
    }
    if (prefs.autoSkipOutro && outro && !skipped.current.outro && t >= outro.start && t < outro.end - 1) {
      skipped.current.outro = true;
      if (video.current) video.current.currentTime = outro.end >= duration - 2 ? duration - 1 : outro.end;
      say("Skipped outro");
    }
  };

  /** Runs when the video ends, or a moment before in case the end event never comes. */
  const finish = () => {
    if (advanced.current) return;
    advanced.current = true;
    save();
    void api.finishEpisode(anime.id, episode).catch(() => {});
    if (prefs.autoNext && nextEp !== null) {
      say(`Next: ${episodeName(anime, nextEp)}`);
      void playEpisode(nextEp);
    }
  };

  const seekFromPointer = (e: React.PointerEvent<HTMLDivElement>) => {
    const v = video.current;
    if (!v || !v.duration) return;
    const r = e.currentTarget.getBoundingClientRect();
    const to = Math.max(0, Math.min(1, (e.clientX - r.left) / r.width)) * v.duration;
    v.currentTime = to;
  };

  // While the video loads, show how much of its start is ready.
  useEffect(() => {
    if (!stream || duration) return;
    let live = true;
    const timer = setInterval(() => api.streamReady(stream.stream_id).then((r) => live && setReady(r), () => {}), 2000);
    return () => {
      live = false;
      clearInterval(timer);
    };
  }, [stream, duration]);


  // The start of the video is all here but the player still cannot read it (an odd file layout or a codec it
  // lacks): convert it. The mirror is never changed unless the viewer picks another one.
  const dataReady = (ready ?? 0) >= 1;
  useEffect(() => {
    if (!stream || duration || !dataReady) return;
    const timer = setTimeout(() => void convert(), 45_000);
    return () => clearTimeout(timer);
  }, [stream, duration, dataReady, convert]);

  if (error) {
    return (
      <div className="flex h-full flex-col items-start gap-5 p-8">
        <button onClick={nav.back} aria-label="Back" className="flex h-11 w-11 items-center"><Icon name="back" size={26} /></button>
        <ErrorLine error={error} />
        <div className="flex gap-2.5">
          <Button onClick={() => setAttempt((n) => n + 1)}>Try again</Button>
          <Button variant="secondary" onClick={nav.back}>Back</Button>
        </div>
      </div>
    );
  }

  const fade = `transition-opacity duration-controls ease-snap ${!locked && (showControls || menu || !duration) ? "opacity-100" : "pointer-events-none opacity-0"}`;
  const v = video.current;
  const volume = prefs.volume;
  const inIntro = !!skip.intro && time >= skip.intro.start && time < skip.intro.end - 1;
  const inOutro = !!skip.outro && time >= skip.outro.start && time < skip.outro.end - 1;
  // One button, like a streaming site: skip the intro, skip the ending, or go to the next episode near the end.
  const endingZone = duration > 30 && (time >= duration - 25 || (inOutro && !!skip.outro && skip.outro.end >= duration - 2));
  // Cuts on the seek bar where the opening, the ending and the next-episode prompt begin.
  const marks: { label: string; at: number }[] = [
    ...(skip.intro ? [{ label: "Opening starts", at: skip.intro.start }, { label: "Opening ends", at: skip.intro.end }] : []),
    ...(skip.outro ? [{ label: "Ending starts", at: skip.outro.start }] : []),
    ...(nextEp !== null && duration > 30 ? [{ label: "Next episode", at: Math.max(0, duration - 25) }] : []),
  ].filter((m) => m.at > 0 && m.at < duration);
  const cuts = [...new Set(marks.map((m) => m.at))].sort((x, y) => x - y);
  const edges = duration > 0 ? [0, ...cuts, duration] : [0, 1];
  const parts = edges.slice(0, -1).map((start, i) => ({ start, end: edges[i + 1] }));
  const skipAction: { label: string; run: () => void } | null = !playing || !duration
    ? null
    : inIntro && skip.intro
      ? { label: "Skip intro", run: () => { if (video.current && skip.intro) video.current.currentTime = skip.intro.end; } }
      : endingZone && nextEp !== null
        ? { label: "Next episode", run: () => void playEpisode(nextEp) }
        : inOutro && skip.outro
          ? { label: "Skip outro", run: () => { if (video.current && skip.outro) video.current.currentTime = Math.min(skip.outro.end, duration - 1); } }
          : null;
  const audio = audioTracks();
  const subTracks = tracks();
  const isHls = !isCinema(anime) || !!stream?.url.includes(".m3u8");
  const directCandidates = (mirrorList ?? []).filter((c) => !c.magnet.startsWith("magnet:"));
  const isDirectHttp = isCinema(anime) && !isHls && ((!!activeInput.current && !activeInput.current.startsWith("magnet:")) || directCandidates.length > 0);
  const quality = (() => {
    if (isHls) {
      if (hlsLevel === -1) {
        const active = hlsLevels.find((l) => l.index === activeHlsLevel)?.label;
        return active ? `Auto (${active})` : "Auto";
      }
      return hlsLevels.find((l) => l.index === hlsLevel)?.label ?? "Auto";
    }
    const found = (mirrorList ?? []).find((c) => c.magnet === activeInput.current);
    return found?.quality ?? "Auto";
  })();
  const subRelease = (mirrorList ?? []).find((c) => c.subtitles.includes("Sub"));
  const dubRelease = (mirrorList ?? []).find((c) => c.subtitles.includes("Dub"));
  const activeRelease = (mirrorList ?? []).find((c) => c.magnet === activeInput.current);
  const audioMode: "Sub" | "Dub" = activeRelease?.subtitles.includes("Dub") ? "Dub" : "Sub";
  const switchAudioMode = (mode: "Sub" | "Dub") => {
    const target = mode === "Dub" ? dubRelease : subRelease;
    if (!target || target.magnet === activeInput.current) return;
    save();
    nav.replace({ name: "player", anime, episode, input: target.magnet });
  };
  const pickQuality = (idx: number) => {
    hlsLevelRef.current = idx;
    setHlsLevel(idx);
    const hls = hlsRef.current;
    if (!hls) return;
    hls.autoLevelCapping = -1;
    // Setting currentLevel flushes already-buffered segments of other qualities; loadLevel + nextLevel lock ABR.
    hls.currentLevel = idx;
    hls.nextLevel = idx;
    hls.loadLevel = idx;
  };

  return (
    <div
      ref={root}
      onMouseMove={wake}
      onClick={() => setMenu(null)}
      className={`relative h-full overflow-hidden bg-black ${showControls || menu ? "" : "cursor-none"}`}
    >
      {stream && (
        <video
          ref={video}
          src={stream.url.includes(".m3u8") ? undefined : stream.url}
          crossOrigin="anonymous"
          className="absolute inset-0 h-full w-full bg-black"
          style={{ objectFit: prefs.fit === "fill" ? "fill" : prefs.fit }}
          onClick={(e) => { e.stopPropagation(); if (menu) setMenu(null); else toggle(); }}
          onLoadedMetadata={(e) => { syncBuffered(e.currentTarget); onLoaded(); }}
          onDurationChange={(e) => verifyLength(e.currentTarget)}
          onProgress={(e) => syncBuffered(e.currentTarget)}
          onTimeUpdate={(e) => onTime(e.currentTarget.currentTime)}
          onPlay={() => { setPlaying(true); wake(); }}
          onPause={() => { setPlaying(false); setShowControls(true); save(); }}
          onEnded={finish}
          onError={() => setError({ kind: "Invalid", message: "This video cannot be played here" })}
        />
      )}

      <div className={`pointer-events-none absolute inset-0 bg-gradient-to-b from-scrim/65 via-transparent via-30% to-scrim/85 ${fade}`} />

      <div className={`absolute inset-x-8 top-6 flex items-center gap-2.5 ${fade}`}>
        <button onClick={(e) => { e.stopPropagation(); leave(); }} aria-label="Back" className="flex h-11 w-11 items-center justify-center transition duration-fast ease-snap hover:opacity-85 active:scale-[0.97]">
          <Icon name="back" size={26} />
        </button>
        <div className="flex-1" />
        <button onClick={(e) => { e.stopPropagation(); setLocked(true); setMenu(null); }} aria-label="Lock controls" title="Lock controls" className="flex h-11 w-11 items-center justify-center transition duration-fast ease-snap hover:opacity-85 active:scale-[0.97]">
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

      {(!stream || !duration) && <LogoLoader label={stream ? "Loading video" : "Connecting"} step={stream ? 1 : 0} title={anime.title} subtitle={episodeName(anime, episode)} image={anime.banner_url ?? anime.cover_url} percent={ready} onCancel={leave} />}

      {stats && v && (
        <div className="absolute left-8 top-24 rounded-m bg-scrim/80 px-4 py-3 text-caption tabular-nums leading-6">
          <div>Resolution: {v.videoWidth} × {v.videoHeight}</div>
          <div>Start: source {((timing.current.stream - timing.current.begin) / 1000).toFixed(1)} s, first picture {((timing.current.loaded - timing.current.stream) / 1000).toFixed(1)} s</div>
          <div>Dropped frames: {v.getVideoPlaybackQuality().droppedVideoFrames} of {v.getVideoPlaybackQuality().totalVideoFrames}</div>
          <div>Sound: {converted.current ? `converted by the app (${delayMs} ms, picture starts ${converted.current.skew} ms after the sound in the file)` : "played directly"}</div>
          <div>Buffered to: {clock(v.buffered.length ? v.buffered.end(v.buffered.length - 1) : 0)}</div>
          <div>Speed: {speed}x · Volume: {Math.round(volume * 100)}%</div>
          <div>Fit: {prefs.fit}</div>
        </div>
      )}

      {lines.some((l) => !l.top) && (
        <div
          className="pointer-events-none absolute inset-x-0 flex flex-col items-center gap-1 px-16 transition-[bottom] duration-controls ease-snap"
          style={{ bottom: showControls || menu ? 150 : 48 }}
        >
          <SubLines lines={lines.filter((l) => !l.top)} size={prefs.subSize} look={prefs.subStyle} />
        </div>
      )}
      {lines.some((l) => l.top) && (
        <div className="pointer-events-none absolute inset-x-0 top-20 flex flex-col items-center gap-1 px-16">
          <SubLines lines={lines.filter((l) => l.top)} size={prefs.subSize} look={prefs.subStyle} />
        </div>
      )}

      {wrongFile && (
        <div className="absolute left-1/2 top-24 flex -translate-x-1/2 items-center gap-4 rounded-m bg-scrim/85 px-5 py-3 text-body" role="alert">
          <span>This looks like a different video than the one you picked.</span>
          <button
            onClick={(e) => {
              e.stopPropagation();
              const cur = activeInput.current;
              if (cur) autoState.failed.add(cur);
              const list = mirrorRef.current ?? [];
              const quality = list.find((c) => c.magnet === cur)?.quality;
              const pool = autoOrder(list).filter((c) => !autoState.failed.has(c.magnet));
              const next = pool.find((c) => c.quality === quality) ?? pool[0];
              setWrongFile(false);
              if (!next) return say("No other file to try");
              autoState.manual = true;
              nav.replace({ name: "player", anime, episode, input: next.magnet });
            }}
            className="h-9 rounded-s bg-accent px-4 text-body font-semibold transition duration-fast ease-snap hover:opacity-90 active:scale-[0.97]"
          >
            Try another file
          </button>
          <button onClick={(e) => { e.stopPropagation(); setWrongFile(false); }} className="text-text-muted transition hover:text-text">Keep watching</button>
        </div>
      )}

      {toast && <div className="absolute left-1/2 top-24 -translate-x-1/2 rounded-m bg-scrim/80 px-4 py-2.5 text-body" role="status">{toast}</div>}

      {skipAction && (
        <button
          key={skipAction.label}
          onClick={(e) => {
            e.stopPropagation();
            skipAction.run();
          }}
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
            onPointerDown={(e) => { e.currentTarget.setPointerCapture(e.pointerId); seekFromPointer(e); }}
            onPointerMove={(e) => e.buttons === 1 && seekFromPointer(e)}
          >
            {/* The bar is cut into parts at the opening, the ending and the next-episode point. */}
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
          {/* The title sits in the middle of the row, under the bar. It hides when the window is too narrow for it (under 1200 px). */}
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
              <ControlButton icon={muted || volume === 0 ? "volumeMute" : "volume"} label={muted ? "Unmute" : "Mute"} onClick={toggleMute} />
              <Slider label="Volume" value={muted ? 0 : volume} onChange={setVolume} className="w-24" />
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
                        {(e.thumb_url ?? anime.banner_url ?? anime.cover_url) && <img src={(e.thumb_url ?? anime.banner_url ?? anime.cover_url)!} alt="" loading="lazy" className="h-full w-full object-cover" />}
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
                  {fileAudioTracks.length > 0 ? (
                    englishOnly(fileAudioTracks).map((t) => (
                      <Row
                        key={t.index}
                        label={t.label}
                        checked={t.index === audioIdx}
                        onClick={() => void pickAudioTrack(t.index, t.label)}
                      />
                    ))
                  ) : audio.length === 0 ? (
                    <Row label="Original audio" checked />
                  ) : (
                    audio.map((t, i) => ({ t, i })).filter(({ t }) => englishOnly(audio).includes(t)).map(({ t, i }) => (
                      <Row
                        key={i}
                        label={t.label || t.language || `Track ${i + 1}`}
                        checked={t.enabled}
                        onClick={() => { audio.forEach((a, n) => (a.enabled = n === i)); tick((n) => n + 1); }}
                      />
                    ))
                  )}
                  <div className="mt-1 border-t border-divider px-4 py-2.5">
                    <div className="flex justify-between text-text-muted">
                      <span>Volume Boost</span>
                      <span>{boost === 0 ? "Off" : `${Math.round((1 + boost * 2) * 100)}%`}</span>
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
                        onChange={(fit) => setPrefs({ fit })}
                        items={[{ id: "contain", label: "Contain" }, { id: "cover", label: "Cover" }, { id: "fill", label: "Fill" }]}
                      />
                      <div className="my-1 border-t border-divider" />
                      {isHls || isDirectHttp ? (
                        <>
                          <Row icon="browse" label="Quality" value={quality} more onClick={() => setSub("quality")} />
                          {isHls && subRelease && dubRelease && (
                            <Choice<"Sub" | "Dub">
                              label="Language"
                              value={audioMode}
                              onChange={switchAudioMode}
                              items={[{ id: "Sub", label: "Sub" }, { id: "Dub", label: "Dub" }]}
                            />
                          )}
                        </>
                      ) : (
                        <Row icon="browse" label="Mirror" value={quality} more onClick={openMirrors} />
                      )}
                      <Row icon="play" label="Speed" value={speed === 1 ? "Normal" : `${speed}x`} more onClick={() => setSub("speed")} />
                      {!isCinema(anime) && !isHls && <Row icon="play" label="Sound sync" value={delayMs === 0 ? "Default" : `${delayMs > 0 ? "+" : ""}${delayMs} ms`} more onClick={() => setSub("sync")} />}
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
                          onClick={() => { setSpeed(s); if (v) v.playbackRate = s; }}
                        />
                      ))}
                    </>
                  )}
                  {sub === "sync" && (
                    <>
                      <PopoverTitle onBack={() => setSub(null)}>Sound sync</PopoverTitle>
                      <p className="px-4 py-2 text-caption text-text-muted">Sound ahead of the picture? Delay it. Behind? Make it earlier. The video restarts at this point.</p>
                      <div className="flex items-center justify-between gap-2 px-4 py-2">
                        <Button variant="secondary" onClick={() => void nudgeSound(-100)}>Earlier</Button>
                        <span className="tabular-nums">{delayMs > 0 ? "+" : ""}{delayMs} ms</span>
                        <Button variant="secondary" onClick={() => void nudgeSound(100)}>Later</Button>
                      </div>
                      <Row label="Reset" onClick={() => void nudgeSound(-delayRef.current)} />
                    </>
                  )}
                  {sub === "subs" && (
                    <>
                      <PopoverTitle onBack={() => setSub(null)}>Subtitles</PopoverTitle>
                      <Row label="Off" checked={!subsOn || subTracks.length === 0} onClick={() => showSubs(false)} />
                      {subTracks.map((t, i) => (
                        <Row key={i} label={t.label || t.language || `Track ${i + 1}`} checked={subsOn && t === subTrack} onClick={() => showSubs(true, t)} />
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
                    </>
                  )}
                  {sub === "quality" && (
                    <>
                      <PopoverTitle onBack={() => setSub(null)}>Quality</PopoverTitle>
                      {isHls ? (
                        <>
                          <Row
                            label="Auto"
                            value={hlsLevel === -1 ? hlsLevels.find((l) => l.index === activeHlsLevel)?.label : undefined}
                            checked={hlsLevel === -1}
                            onClick={() => pickQuality(-1)}
                          />
                          {hlsLevels.map((lv) => (
                            <Row
                              key={lv.index}
                              label={lv.label}
                              checked={hlsLevel === lv.index}
                              onClick={() => pickQuality(lv.index)}
                            />
                          ))}
                          {hlsLevels.length === 0 && <p className="px-4 py-2 text-caption text-text-muted">Only one quality is available for this stream</p>}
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
                  {sub === "mirror" && (
                    <>
                      <PopoverTitle onBack={() => setSub(null)}>{isHls ? "Server" : "Mirror"}</PopoverTitle>
                      {!isHls && <div className="px-4 pb-2"><CodecSelect list={mirrorList ?? []} codec={codec} onChange={setCodec} /></div>}
                      {mirrorList === null ? (
                        <p className="px-4 py-3 text-text-muted">Loading</p>
                      ) : isHls ? (
                        mirrorList.length === 0 ? (
                          <p className="px-4 py-3 text-text-muted">No other servers</p>
                        ) : (
                          mirrorList.map((release) => (
                            <Row
                              key={release.magnet}
                              label={release.label}
                              checked={release.magnet === activeInput.current}
                              onClick={() => {
                                save();
                                { autoState.manual = true; nav.replace({ name: "player", anime, episode, input: release.magnet }); }
                              }}
                            />
                          ))
                        )
                      ) : byCodec(mirrorList, codec).length === 0 ? (
                        <p className="px-4 py-3 text-text-muted">No other mirrors</p>
                      ) : (
                        mirrors(byCodec(mirrorList, codec)).map(({ release, mirror }) => (
                          <Row
                            key={release.magnet}
                            label={`${release.quality} · Mirror ${mirror}`}
                            checked={release.magnet === activeInput.current}
                            onClick={() => {
                              save();
                              { autoState.manual = true; nav.replace({ name: "player", anime, episode, input: release.magnet }); }
                            }}
                          />
                        ))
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
                      <Row icon="camera" label="Screenshot" hint="S" onClick={() => { setMenu(null); void screenshot(); }} />
                      <Row icon="keyboard" label="Keyboard Shortcuts" onClick={() => setSub("keys")} more />
                      <Row icon="pip" label="Picture-in-Picture" hint="I" onClick={() => { setMenu(null); void pip(); }} />
                    </>
                  )}
                </Popover>
              )}
            </div>

            <ControlButton icon="fullscreen" label="Full screen" onClick={fullscreen} />
          </div>
        </div>
      </div>
    </div>
  );
}
