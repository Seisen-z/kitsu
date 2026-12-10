import { useState } from "react";
import { api } from "../api";
import { PosterCard, PosterGrid, PosterSkeletons } from "../components/PosterCard";
import { Tabs } from "../components/Tabs";
import { Empty, ErrorLine } from "../components/ui";
import { useAsync } from "../hooks";
import { isCinema } from "../lib";
import { useNav } from "../nav";
import { STATUSES, type WatchEntry, type WatchStatus } from "../types";

function badge(e: WatchEntry): string | undefined {
  if (e.status === "Planned" || e.status === "Dropped") return undefined;
  const total = e.anime.episodes;
  if (isCinema(e.anime)) return e.anime.format === "MOVIE" ? undefined : `${e.episodes_watched} watched`;
  return total ? `Ep ${e.episodes_watched} of ${total}` : `Ep ${e.episodes_watched}`;
}

function progress(e: WatchEntry): number | undefined {
  const total = e.anime.episodes;
  if (e.status === "Planned" || e.status === "Dropped" || !total) return undefined;
  return Math.min(1, e.episodes_watched / total);
}

export function Watchlist() {
  const nav = useNav();
  const [status, setStatus] = useState<WatchStatus>("Watching");
  const list = useAsync(() => api.watchlist(status), [status]);

  return (
    <div className="p-8">
      <h1 className="font-display text-title-l font-bold">Watchlist</h1>
      <div className="mt-3.5">
        <Tabs items={STATUSES} value={status} onChange={setStatus} />
      </div>
      <div className="mt-5">
        {list.error ? (
          <ErrorLine error={list.error} retry={list.retry} />
        ) : list.loading && !list.data ? (
          <PosterSkeletons />
        ) : list.data && list.data.length === 0 ? (
          <div className="flex items-center gap-4">
            <Empty>Nothing here yet</Empty>
            <button onClick={() => nav.tab({ name: "search" })} className="text-body-l text-accent hover:underline">
              Search
            </button>
          </div>
        ) : (
          <PosterGrid>
            {(list.data ?? []).map((e) => (
              <PosterCard
                key={e.anime.id}
                anime={e.anime}
                badge={badge(e)}
                progress={progress(e)}
                onOpen={() => nav.go({ name: "details", id: e.anime.id })}
              />
            ))}
          </PosterGrid>
        )}
      </div>
    </div>
  );
}
