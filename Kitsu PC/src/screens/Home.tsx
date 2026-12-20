import { Cover } from "../components/Cover";
import { SearchCenter } from "../components/SearchCenter";
import { useState } from "react";
import { api, cached } from "../api";
import { Carousel, CarouselItem } from "../components/Carousel";
import { EpisodeCard, EpisodeGrid, EpisodeSkeletons } from "../components/EpisodeCard";
import { Icon } from "../components/Icon";
import { PosterCard } from "../components/PosterCard";
import { ErrorLine, Heading, Skeleton } from "../components/ui";
import { Spotlight } from "../components/Spotlight";
import { LastWatched } from "../components/LastWatched";
import { useAsync } from "../hooks";
import { clockTime, formatLabel } from "../lib";
import { useNav } from "../nav";
import type { AnimeSummary } from "../types";

function Ranked({ items }: { items: AnimeSummary[] }) {
  const nav = useNav();
  return (
    <ol className="flex flex-col">
      {items.slice(0, 10).map((a, n) => (
        <li key={a.id}>
          <button
            onClick={() => nav.go({ name: "details", id: a.id })}
            className="flex h-[72px] w-full items-center gap-4 border-b border-divider text-left transition duration-fast ease-snap hover:opacity-85 active:scale-[0.99]"
          >
            <span className="w-7 flex-none text-right font-display text-section font-bold text-text-muted">{n + 1}</span>
            <div className="h-14 w-10 flex-none overflow-hidden rounded-s bg-field">
              <Cover src={a.cover_url} title={a.title} />
            </div>
            <div className="min-w-0 flex-1">
              <div className="truncate text-body-l font-semibold">{a.title}</div>
              <div className="truncate text-caption text-text-muted">{[formatLabel(a.format), a.genres.slice(0, 2).join(", ")].filter(Boolean).join(" · ")}</div>
            </div>
            {a.score !== null && (
              <span className="flex flex-none items-center gap-1 text-body text-text-soft">
                <Icon name="star" size={14} /> {(a.score / 10).toFixed(1)}
              </span>
            )}
          </button>
        </li>
      ))}
    </ol>
  );
}

export function Home() {
  const nav = useNav();
  const feed = useAsync(() => api.homeFeed(), []);
  const f = feed.data;
  const [backdrop, setBackdrop] = useState<string | null>(null);
  const open = (id: number) => nav.go({ name: "details", id });

  if (feed.error && !f) {
    return <div className="p-8"><ErrorLine error={feed.error} retry={feed.retry} /></div>;
  }

  return (
    <div className="relative p-8">
      {/* The current spotlight, blurred and faded out, fills the top of the page. */}
      {backdrop && (
        <div className="pointer-events-none absolute inset-x-0 top-0 -z-0 h-[560px] overflow-hidden">
          <img key={backdrop} src={cached(backdrop)!} alt="" className="screen-in h-full w-full scale-125 object-cover opacity-40 blur-3xl" />
          <div className="absolute inset-0 bg-gradient-to-b from-transparent to-bg" />
        </div>
      )}
      <div className="relative">
        <div className="mb-6"><SearchCenter scope="anime" /></div>
      {f ? <Spotlight items={f.spotlight} onActive={(a) => setBackdrop(a.banner_url ?? a.cover_url)} /> : <Skeleton className="h-[380px] rounded-xl" />}
      <LastWatched scope="anime" />

      <div className="mt-10 flex gap-10">
        <section className="min-w-0 flex-1">
          <div className="mb-4 flex items-end justify-between">
            <Heading>Latest Episodes</Heading>
            <button onClick={() => nav.tab({ name: "latest" })} className="text-body text-accent hover:underline">View all</button>
          </div>
          {f ? (
            <EpisodeGrid min={190}>
              {f.latest_episodes.slice(0, 8).map(({ anime, airing }) => (
                <EpisodeCard
                  key={`${anime.id}-${airing.episode}`}
                  anime={anime}
                  badge={clockTime(airing.airs_at)}
                  label={`Episode ${airing.episode}`}
                  title={anime.title}
                  onOpen={() => open(anime.id)}
                />
              ))}
            </EpisodeGrid>
          ) : (
            <EpisodeSkeletons count={8} min={190} />
          )}
        </section>
        <section className="w-[360px] flex-none">
          <Heading className="mb-2">Popular Shows</Heading>
          {f ? <Ranked items={f.popular} /> : <Skeleton className="h-96" />}
        </section>
      </div>

      {f && (
        <>
          <Carousel title="This Season" tag={f.season_label}>
            {f.this_season.map((a) => (
              <CarouselItem key={a.id}><PosterCard anime={a} onOpen={() => open(a.id)} /></CarouselItem>
            ))}
          </Carousel>
          <Carousel title="Recently Updated">
            {f.recently_updated.map((a) => (
              <CarouselItem key={a.id}><PosterCard anime={a} onOpen={() => open(a.id)} /></CarouselItem>
            ))}
          </Carousel>
        </>
      )}
      </div>
    </div>
  );
}
