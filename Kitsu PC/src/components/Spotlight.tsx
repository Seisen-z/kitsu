import { BlurImg } from "./BlurImg";
import { Cover } from "./Cover";
import { useEffect, useState } from "react";
import { Button, Grain } from "./ui";
import { Icon } from "./Icon";
import { formatLabel, heroGradient } from "../lib";
import { useNav } from "../nav";
import type { AnimeSummary } from "../types";

const SLIDE_MS = 8000;

/** The featured block at the top of Home and the Movies and TV pages: one big feature and a list of what is next. */
export function Spotlight({ items: all, onActive }: { items: AnimeSummary[]; onActive: (a: AnimeSummary) => void }) {
  const nav = useNav();
  const items = all.slice(0, 5);
  const [i, setI] = useState(0);
  const count = items.length;

  // Advance on a timer. Picking an item by hand restarts it.
  useEffect(() => {
    if (count < 2) return;
    const t = setTimeout(() => setI((n) => (n + 1) % count), SLIDE_MS);
    return () => clearTimeout(t);
  }, [i, count]);

  const a = items[i];
  useEffect(() => {
    if (a) onActive(a);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [a?.id]);
  if (!a) return null;

  const open = () => nav.go({ name: "details", id: a.id });
  const facts = [formatLabel(a.format), a.year, a.episodes && `${a.episodes} eps`, ...a.genres.slice(0, 2)].filter(Boolean);

  return (
    <div className="grid h-[430px] grid-cols-[1fr_340px] gap-4">
      <div className="relative overflow-hidden rounded-xl border border-border-card" style={{ background: heroGradient(a.cover_color) }}>
        {a.banner_url && <BlurImg key={a.id} src={a.banner_url} preview={a.cover_url} className="screen-in absolute inset-0 h-full w-full object-cover" />}
        <Grain />
        <div className="absolute inset-0 bg-gradient-to-t from-scrim/95 via-scrim/30 to-transparent to-80%" />
        <button onClick={open} aria-label={`Open ${a.title}`} className="absolute inset-0" />
        <div className="pointer-events-none absolute inset-x-8 bottom-8">
          <div className="flex items-center gap-2.5 text-body text-text-soft">
            {a.score !== null && (
              <span className="flex items-center gap-1.5 rounded-s bg-accent px-2 py-0.5 text-caption font-bold text-on-accent">
                <Icon name="star" size={12} /> {(a.score / 10).toFixed(1)}
              </span>
            )}
            <span>{facts.join("  ·  ")}</span>
          </div>
          <h1 key={a.id} className="screen-in mt-2.5 line-clamp-2 max-w-[760px] font-display text-display-l font-bold">{a.title}</h1>
          {a.synopsis && <p className="mt-2.5 line-clamp-2 max-w-[640px] text-body-l text-text-synopsis">{a.synopsis}</p>}
          <div className="pointer-events-auto mt-5 flex gap-3">
            <Button icon="play" onClick={open}>Watch now</Button>
          </div>
        </div>
      </div>

      <div className="flex flex-col gap-2 overflow-hidden rounded-xl border border-border-card bg-surface p-2" role="tablist" aria-label="Spotlight">
        <div className="px-3 pb-1 pt-2 text-caption font-semibold uppercase tracking-[0.14em] text-text-muted">Featured</div>
        {items.map((s, n) => {
          const active = n === i;
          return (
            <button
              key={s.id}
              role="tab"
              aria-selected={active}
              onClick={() => setI(n)}
              className={`relative flex min-h-0 flex-1 items-center gap-3 overflow-hidden rounded-m px-2.5 text-left transition duration-fast ease-snap active:scale-[0.99] ${active ? "bg-selected" : "hover:bg-field"}`}
            >
              <div className="h-[52px] w-[38px] flex-none overflow-hidden rounded-s bg-field">
                <Cover src={s.cover_url} title={s.title} />
              </div>
              <div className="min-w-0 flex-1">
                <div className={`truncate text-body font-semibold ${active ? "text-text" : "text-text-soft"}`}>{s.title}</div>
                <div className="truncate text-caption text-text-muted">{[formatLabel(s.format), s.year].filter(Boolean).join(" · ")}</div>
              </div>
              {active && count > 1 && (
                <span key={`${s.id}-${i}`} className="absolute inset-x-0 bottom-0 h-[3px] origin-left bg-accent" style={{ animation: `spot-fill ${SLIDE_MS}ms linear forwards` }} />
              )}
            </button>
          );
        })}
      </div>
    </div>
  );
}
