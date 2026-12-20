import { useEffect, useRef, useState } from "react";
import { api, toCoreError } from "../api";
import { removeDownload, startDownload, useDownloads } from "../downloads";
import { autoOrder, isCinema, sizeLabel } from "../lib";
import { useNav } from "../nav";
import type { AnimeSummary, Candidate } from "../types";
import { Icon } from "./Icon";

type Picker = { loading: boolean; error: string | null; releases: Candidate[]; kind: "Sub" | "Dub"; heights: number[] | null };

/** Round button for one episode or movie. Pressing it asks for the quality, then saves it. A ring shows progress, a check means it is on this PC. */
export function DownloadButton({ anime, episode, className = "" }: { anime: AnimeSummary; episode: number; className?: string }) {
  const nav = useNav();
  const dl = useDownloads();
  const [note, setNote] = useState<string | null>(null);
  const [picker, setPicker] = useState<Picker | null>(null);
  const root = useRef<HTMLDivElement>(null);
  const d = dl.find(anime.id, episode);
  const starting = !d && dl.isPending(anime.id, episode);
  const running = d && (d.state === "starting" || d.state === "downloading");

  useEffect(() => {
    if (!picker) return;
    const away = (e: PointerEvent) => !root.current?.contains(e.target as Node) && setPicker(null);
    const key = (e: KeyboardEvent) => e.key === "Escape" && setPicker(null);
    document.addEventListener("pointerdown", away);
    document.addEventListener("keydown", key);
    return () => {
      document.removeEventListener("pointerdown", away);
      document.removeEventListener("keydown", key);
    };
  }, [picker]);

  const fail = (message: string) => {
    setNote(message);
    window.setTimeout(() => setNote(null), 4000);
  };

  const begin = async (magnet: string) => {
    setPicker(null);
    const r = await startDownload(anime, episode, magnet);
    if (!r.ok) fail(r.message);
  };

  const open = async () => {
    setPicker({ loading: true, error: null, releases: [], kind: "Sub", heights: null });
    try {
      const found = await api.releases(anime, episode);
      const releases = isCinema(anime) ? autoOrder(found) : found;
      if (releases.length === 0) return setPicker({ loading: false, error: "No source has this episode yet.", releases: [], kind: "Sub", heights: null });
      const kind = releases.some((r) => r.subtitles.includes("Sub")) ? "Sub" : "Dub";
      setPicker({ loading: false, error: null, releases, kind, heights: null });
      if (!isCinema(anime)) void loadHeights(releases, kind);
    } catch (e) {
      setPicker({ loading: false, error: toCoreError(e).message, releases: [], kind: "Sub", heights: null });
    }
  };

  // Anime streams offer their qualities inside the stream, so they are read from the first source of the chosen language.
  const loadHeights = async (releases: Candidate[], kind: "Sub" | "Dub") => {
    const source = releases.find((r) => r.subtitles.includes(kind)) ?? releases[0];
    setPicker((p) => p && { ...p, kind, heights: null });
    const heights = await api.downloadQualities(source.magnet).catch(() => []);
    setPicker((p) => p && { ...p, kind, heights });
  };

  const click = async (e: React.MouseEvent) => {
    e.stopPropagation();
    if (starting || running || d?.state === "done") return nav.tab({ name: "downloads" });
    if (picker) return setPicker(null);
    if (d?.state === "failed") await removeDownload(anime.id, episode);
    void open();
  };

  const label = d?.state === "done" ? "Downloaded" : running || starting ? "Downloading" : d?.state === "failed" ? "Download failed. Try again" : "Download";
  const pct = Math.round((d?.progress ?? 0) * 100);
  const source = picker ? picker.releases.find((r) => r.subtitles.includes(picker.kind)) ?? picker.releases[0] : undefined;
  const both = !!picker && picker.releases.some((r) => r.subtitles.includes("Sub")) && picker.releases.some((r) => r.subtitles.includes("Dub"));

  const row = "flex w-full items-center justify-between gap-3 rounded-s px-3 py-2 text-left text-body hover:bg-selected";
  return (
    <div ref={root} className={`relative ${className}`} onClick={(e) => e.stopPropagation()}>
      <button
        onClick={click}
        aria-label={label}
        title={label}
        className="flex h-9 w-9 items-center justify-center rounded-full bg-scrim/70 backdrop-blur-sm transition duration-fast ease-snap hover:opacity-85 active:scale-[0.94]"
      >
        {starting || picker?.loading || (running && d!.progress <= 0) ? (
          <span className="h-4 w-4 animate-spin rounded-full border-2 border-white/30 border-t-accent" />
        ) : running ? (
          <svg width="22" height="22" viewBox="0 0 22 22" aria-hidden="true">
            <circle cx="11" cy="11" r="8.5" fill="none" stroke="rgba(255,255,255,.25)" strokeWidth="2.5" />
            <circle cx="11" cy="11" r="8.5" fill="none" stroke="var(--color-accent, #e8203c)" strokeWidth="2.5" strokeLinecap="round" strokeDasharray={`${(pct / 100) * 53.4} 53.4`} transform="rotate(-90 11 11)" />
          </svg>
        ) : d?.state === "done" ? (
          <span className="text-accent"><Icon name="check" size={18} /></span>
        ) : d?.state === "failed" ? (
          <span className="text-accent"><Icon name="info" size={18} /></span>
        ) : (
          <Icon name="download" size={18} />
        )}
      </button>
      {picker && !picker.loading && (
        <div role="menu" className="absolute right-0 top-11 z-20 w-64 rounded-m border border-outline bg-field p-1.5 shadow-lg">
          <div className="px-3 pb-1 pt-1.5 text-caption text-text-muted">Download quality</div>
          {picker.error ? (
            <div className="px-3 py-2 text-body text-danger">{picker.error}</div>
          ) : isCinema(anime) ? (
            picker.releases.slice(0, 8).map((r, i, all) => {
              const mirror = all.slice(0, i + 1).filter((m) => m.quality === r.quality).length;
              return (
                <button key={r.magnet} role="menuitem" className={row} onClick={() => void begin(r.magnet)}>
                  <span>{r.quality} · Mirror {mirror}</span>
                  <span className="text-caption text-text-muted">{r.size_bytes ? sizeLabel(r.size_bytes) : ""}</span>
                </button>
              );
            })
          ) : (
            <>
              {both && (
                <div className="mb-1 flex gap-1 px-1.5">
                  {(["Sub", "Dub"] as const).map((k) => (
                    <button key={k} onClick={() => void loadHeights(picker.releases, k)} className={`flex-1 rounded-s py-1.5 text-body ${picker.kind === k ? "bg-selected font-semibold" : "text-text-muted hover:bg-selected"}`}>{k}</button>
                  ))}
                </div>
              )}
              {picker.heights === null ? (
                <div className="px-3 py-2 text-body text-text-muted">Checking qualities…</div>
              ) : (
                <>
                  <button role="menuitem" className={row} onClick={() => source && void begin(source.magnet)}>
                    <span>Best available</span>
                    <span className="text-caption text-text-muted">{picker.heights[0] ? `${picker.heights[0]}p` : ""}</span>
                  </button>
                  {picker.heights.map((h) => (
                    <button key={h} role="menuitem" className={row} onClick={() => source && void begin(`${source.magnet}#q=${h}`)}>
                      <span>{h}p</span>
                    </button>
                  ))}
                </>
              )}
            </>
          )}
        </div>
      )}
      {note && <div role="alert" className="absolute right-0 top-11 z-10 w-56 rounded-m border border-outline bg-field p-2.5 text-caption shadow-lg">{note}</div>}
    </div>
  );
}
