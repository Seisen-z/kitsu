import { Cover } from "../components/Cover";
import { useMemo, useState } from "react";
import { api } from "../api";
import { Chip, Empty, ErrorLine, Grain, IconButton, PageHeader, Skeleton } from "../components/ui";
import { useAsync } from "../hooks";
import { clockTime, countdown, formatLabel, posterGradient } from "../lib";
import { useNav } from "../nav";
import type { AiringItem } from "../types";

const DAY = 86_400_000;
const DAYS = 14;
const SHOWN = 7;
const startOfDay = (ms: number) => new Date(new Date(ms).setHours(0, 0, 0, 0)).getTime();

function Card({ item }: { item: AiringItem }) {
  const nav = useNav();
  const { anime, airing } = item;
  const aired = airing.airs_at * 1000 <= Date.now();
  return (
    <button
      onClick={() => nav.go({ name: "details", id: anime.id })}
      className="flex w-full gap-5 rounded-l border border-border-card p-4 text-left transition duration-fast ease-snap hover:opacity-85 active:scale-[0.99]"
    >
      <div className="relative aspect-[2/3] w-[104px] flex-none overflow-hidden rounded-m" style={{ background: posterGradient(anime) }}>
        <Cover src={anime.cover_url} title={anime.title} className="absolute inset-0 h-full w-full object-cover" />
        <Grain />
      </div>
      <div className="min-w-0 flex-1">
        <div className="flex items-baseline justify-between gap-4">
          <h3 className="truncate font-display text-section font-semibold">{anime.title}</h3>
          <span className="flex-none text-body text-text-muted">{clockTime(airing.airs_at)}</span>
        </div>
        <div className="mt-1 text-body-l text-accent">
          Episode {airing.episode} · {aired ? "Aired" : `in ${countdown(airing.airs_at)}`}
        </div>
        {anime.synopsis && <p className="mt-2 line-clamp-2 text-body text-text-synopsis">{anime.synopsis}</p>}
        <div className="mt-3 flex flex-wrap gap-2">
          {formatLabel(anime.format) && <Chip>{formatLabel(anime.format)}</Chip>}
          {anime.genres.slice(0, 3).map((g) => <Chip key={g}>{g}</Chip>)}
        </div>
      </div>
    </button>
  );
}

export function Schedule() {
  const sched = useAsync(() => api.airingSchedule(), []);
  const days = useMemo(() => {
    const today = startOfDay(Date.now());
    return Array.from({ length: DAYS }, (_, i) => today + i * DAY);
  }, []);
  const [first, setFirst] = useState(0);
  const [day, setDay] = useState(days[0]);

  const items = useMemo(() => {
    const seen = new Set<string>();
    return (sched.data ?? [])
      .filter((i) => startOfDay(i.airing.airs_at * 1000) === day)
      .filter((i) => !seen.has(`${i.anime.id}-${i.airing.episode}`) && seen.add(`${i.anime.id}-${i.airing.episode}`))
      .sort((a, b) => a.airing.airs_at - b.airing.airs_at);
  }, [sched.data, day]);

  return (
    <div className="p-8">
      <PageHeader title="Schedule" subtitle="Episodes airing in the next two weeks, in your time" />
      <div className="mt-6 flex items-center gap-3">
        <IconButton icon="back" label="Earlier days" onClick={() => setFirst((f) => Math.max(0, f - SHOWN))} className={first === 0 ? "pointer-events-none opacity-30" : ""} />
        <div role="tablist" aria-label="Day" className="grid flex-1 grid-cols-7 gap-3">
        {days.slice(first, first + SHOWN).map((d, n) => {
          const i = first + n;
          const on = d === day;
          const date = new Date(d);
          return (
            <button
              key={d}
              role="tab"
              aria-selected={on}
              onClick={() => setDay(d)}
              className={`flex h-24 flex-col items-start justify-center gap-0.5 rounded-m border px-5 transition duration-fast ease-snap active:scale-[0.97] ${
                on ? "border-accent bg-raised" : "border-border-card text-text-muted hover:opacity-85"
              }`}
            >
              <span className="text-body-l">{i === 0 ? "Today" : date.toLocaleDateString(undefined, { weekday: "short" })}</span>
              <span className={`font-display text-section font-semibold ${on ? "text-text" : ""}`}>
                {date.toLocaleDateString(undefined, { month: "short", day: "numeric" })}
              </span>
            </button>
          );
        })}
        </div>
        <IconButton icon="chevronRight" label="Later days" onClick={() => setFirst((f) => Math.min(DAYS - SHOWN, f + SHOWN))} className={first >= DAYS - SHOWN ? "pointer-events-none opacity-30" : ""} />
      </div>

      <div className="mt-6 grid grid-cols-[repeat(auto-fill,minmax(520px,1fr))] gap-4">
        {sched.error && !sched.data ? (
          <ErrorLine error={sched.error} retry={sched.retry} />
        ) : !sched.data ? (
          Array.from({ length: 4 }, (_, i) => <Skeleton key={i} className="h-40" />)
        ) : items.length === 0 ? (
          <Empty>Nothing airs this day</Empty>
        ) : (
          items.map((i) => <Card key={`${i.anime.id}-${i.airing.episode}`} item={i} />)
        )}
      </div>
    </div>
  );
}
