import { useState } from "react";
import "../downloads.css";
import { DownloadFolder } from "../components/DownloadFolder";
import { Cover } from "../components/Cover";
import { Icon } from "../components/Icon";
import { removeDownload, speedOf, useDownloads } from "../downloads";
import { episodeName, isCinema, sizeLabel } from "../lib";
import { useNav } from "../nav";
import type { DownloadItem } from "../types";

const rate = (bytesPerSecond: number) => `${sizeLabel(bytesPerSecond)}/s`;
const name = (d: DownloadItem) => (isCinema(d.anime) && d.anime.format === "MOVIE" ? "Movie" : episodeName(d.anime, d.episode));
const phase = (d: DownloadItem) =>
  d.state === "failed" ? "Failed" : d.state === "starting" ? "Starting" : d.state === "done" ? "Ready to watch" : "Downloading";
const eta = (d: DownloadItem, speed: number) => {
  if (d.state !== "downloading" || speed <= 0 || d.total <= d.bytes) return "";
  const minutes = Math.ceil((d.total - d.bytes) / speed / 60);
  return minutes < 60 ? `in ${minutes} ${minutes === 1 ? "minute" : "minutes"}` : `in about ${Math.round(minutes / 60)} hours`;
};

function Hero({ d }: { d: DownloadItem }) {
  const nav = useNav();
  const log = speedOf(d.anime.id, d.episode);
  const progress = Math.min(100, d.progress * 100);
  const max = Math.max(1, log.peak);
  const bars = [...Array(Math.max(0, 100 - log.values.length)).fill(0), ...log.values];
  return (
    <section className="dl-hero">
      <div className="dl-hero-bg">
        <Cover src={d.anime.banner_url ?? d.anime.cover_url} preview={d.anime.cover_url} title={d.anime.title} lazy={false} className="art h-full w-full object-cover" />
        <div className="dl-hero-overlay" />
      </div>
      <div className="dl-hero-content">
        <div>
          <button className="dl-hero-title" onClick={() => nav.go({ name: "details", id: d.anime.id })} aria-label={`Open ${d.anime.title}`}>
            <h1>{d.anime.title}</h1>
          </button>
          <p className="dl-hero-sub">{name(d)}</p>
        </div>
        <div className="dl-hero-row">
          <div className="dl-hero-info">
            <div className="dl-meta">
              <Icon name="download" size={14} />
              <strong>{sizeLabel(d.bytes)}{d.total > 0 ? ` / ${sizeLabel(d.total)}` : ""}</strong>
            </div>
            <div className="dl-meta">
              <Icon name="clock" size={14} />
              <span>{d.state === "failed" ? "Needs attention" : eta(d, log.speed) || phase(d)}</span>
            </div>
          </div>
          <div className="dl-hero-buttons">
            <span className="dl-percent">{progress.toFixed(progress < 10 ? 1 : 0)}%</span>
            <button className="dl-glass" onClick={() => void removeDownload(d.anime.id, d.episode)}>
              <Icon name="close" size={16} />
              Cancel
            </button>
          </div>
        </div>
        <div className="dl-bar" aria-label={`${d.anime.title} progress`}><div style={{ transform: `scaleX(${progress / 100})` }} /></div>
        {d.state === "failed" && <p className="dl-attention">{d.message || "Could not download. Cancel it and try again."}</p>}
        <div className="dl-stats">
          <div className="dl-stats-info">
            <div><span>NETWORK:</span><strong>{rate(log.speed)}</strong></div>
            <div><span>PEAK:</span><strong>{rate(log.peak)}</strong></div>
            <span className="dl-badge">{isCinema(d.anime) ? "Movies & TV" : "Anime"}</span>
          </div>
          <div className="dl-graph" aria-hidden="true">
            {bars.map((v, i) => <i key={i} style={{ height: `${Math.max(3, (v / max) * 100)}%` }} />)}
          </div>
        </div>
      </div>
    </section>
  );
}

function Row({ d }: { d: DownloadItem }) {
  const nav = useNav();
  const done = d.state === "done";
  const progress = Math.min(100, d.progress * 100);
  const play = () => nav.go({ name: "player", anime: d.anime, episode: d.episode, input: d.magnet });
  const open = () => (done ? play() : nav.go({ name: "details", id: d.anime.id }));
  return (
    <article className="dl-row">
      <button className="dl-cover" onClick={open} aria-label={done ? `Play ${d.anime.title}` : `Open ${d.anime.title}`}>
        <Cover src={d.anime.banner_url ?? d.anime.cover_url} preview={d.anime.cover_url} title={d.anime.title} className="art h-full w-full object-cover" />
      </button>
      <div className="dl-details">
        <button className="dl-title" onClick={() => nav.go({ name: "details", id: d.anime.id })}>{d.anime.title}</button>
        <span className="dl-badge">{name(d)}</span>
        <div className="dl-meta"><Icon name="download" size={14} /><span>{d.total > 0 ? sizeLabel(d.total) : "Unknown size"}</span></div>
        {d.state === "failed" && <p className="dl-attention">{d.message || "Could not download."}</p>}
      </div>
      <div className="dl-right">
        {!done && d.state !== "failed" ? (
          <div className="dl-row-progress">
            <span>{progress.toFixed(progress < 10 ? 1 : 0)}%</span>
            <div className="dl-bar small"><div style={{ transform: `scaleX(${progress / 100})` }} /></div>
          </div>
        ) : (
          <span className="dl-phase">{phase(d)}</span>
        )}
        {done && (
          <button className="dl-primary" onClick={play}><Icon name="play" size={16} />Play</button>
        )}
        <button className="dl-icon" aria-label={done ? "Delete download" : "Cancel download"} title={done ? "Delete" : "Cancel"} onClick={() => void removeDownload(d.anime.id, d.episode)}>
          <Icon name="trash" size={16} />
        </button>
      </div>
    </article>
  );
}

/** One poster card for a show (or movie) with everything saved from it, like a card in Noir's library. */
function Poster({ items, index, open, onToggle }: { items: DownloadItem[]; index: number; open: boolean; onToggle: () => void }) {
  const nav = useNav();
  const first = items[0];
  const anime = first.anime;
  const bytes = items.reduce((n, d) => n + d.total, 0);
  const single = items.length === 1;
  const play = () => nav.go({ name: "player", anime, episode: first.episode, input: first.magnet });
  return (
    <article className="lib-card" style={{ "--i": Math.min(index, 14) } as React.CSSProperties}>
      <button className="lib-card__wrapper" onClick={single ? play : onToggle} aria-expanded={single ? undefined : open} aria-label={single ? `Play ${anime.title}` : `Show episodes of ${anime.title}`}>
        <Cover src={anime.cover_url} title={anime.title} lazy={false} className="art h-full w-full object-cover" />
        <div className="lib-card__overlay">
          <div className="lib-card__top">
            <span className="lib-card__chip"><Icon name="download" size={12} />{sizeLabel(bytes)}</span>
            <span className="lib-card__chip installed"><Icon name="check" size={12} />Downloaded</span>
          </div>
          <div className="lib-card__caption">
            <strong>{anime.title}</strong>
            <span>{single ? name(first) : `${items.length} episodes`}</span>
          </div>
        </div>
      </button>
      {single && (
        <div className="lib-card__hover">
          <button className="lib-card__icon" aria-label={`Delete ${anime.title}`} title="Delete download" onClick={() => void removeDownload(anime.id, first.episode)}>
            <Icon name="trash" size={16} />
          </button>
        </div>
      )}
      <button className="lib-card__action" aria-label={`Play ${anime.title}`} onClick={play}>
        <Icon name="play" size={16} />
      </button>
    </article>
  );
}

export function Downloads() {
  const { items } = useDownloads();
  const [openId, setOpenId] = useState<number | null>(null);
  const active = items.filter((d) => d.state !== "done");
  const done = items.filter((d) => d.state === "done");
  const heroAt = Math.max(0, active.findIndex((d) => d.state === "downloading" || d.state === "starting"));
  const hero = active[heroAt];
  const queued = active.filter((_, i) => i !== heroAt);

  const shows = new Map<number, DownloadItem[]>();
  for (const d of done) shows.set(d.anime.id, [...(shows.get(d.anime.id) ?? []), d]);
  const groups = [...shows.values()].map((g) => g.sort((a, b) => a.episode - b.episode));
  const opened = groups.find((g) => g[0].anime.id === openId);
  const total = done.reduce((n, d) => n + d.total, 0);

  if (items.length === 0) {
    return (
      <div className="dl">
        <div className="dl-empty">
          <img src="/mascot/sleep.png" alt="" width={200} />
          <h3>Your downloads will appear here</h3>
          <p>Open a show or movie and press the download button on an episode. It will show up here, ready to watch without internet.</p>
          <DownloadFolder className="dl-folder" />
        </div>
      </div>
    );
  }

  return (
    <div className="dl">
      {hero ? <Hero d={hero} /> : <div className="dl-top"><h1 className="font-display text-title-l font-bold">Downloads</h1></div>}
      <DownloadFolder className="dl-folder dl-folder-bar" />
      <div className="dl-groups" style={{ marginTop: 16 }}>
        {queued.length > 0 && (
          <section className="dl-group">
            <div className="dl-header"><h2>{hero ? "Queued downloads" : "Downloads"}</h2><span className="dl-count">{queued.length}</span></div>
            {queued.map((d) => <Row key={`${d.anime.id}:${d.episode}`} d={d} />)}
          </section>
        )}
        {groups.length > 0 && (
          <section className="dl-group">
            <div className="dl-header">
              <h2>Library</h2><span className="dl-count">{done.length}</span>
              <span className="dl-size">{sizeLabel(total)} on this PC</span>
            </div>
            <div className="lib-grid">
              {groups.map((g, i) => (
                <Poster key={g[0].anime.id} items={g} index={i} open={g[0].anime.id === openId} onToggle={() => setOpenId(g[0].anime.id === openId ? null : g[0].anime.id)} />
              ))}
            </div>
          </section>
        )}
        {opened && (
          <section className="dl-group">
            <div className="dl-header"><h2>{opened[0].anime.title}</h2><span className="dl-count">{opened.length}</span></div>
            {opened.map((d) => <Row key={d.episode} d={d} />)}
          </section>
        )}
      </div>
    </div>
  );
}
