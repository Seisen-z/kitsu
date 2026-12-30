import { Cover } from "../components/Cover";
import { SearchCenter } from "../components/SearchCenter";
import { useState } from "react";
import { api, cached } from "../api";
import { Carousel, CarouselItem, CategoryStrip, LazySection } from "../components/Carousel";
import { EpisodeCard, EpisodeGrid, EpisodeSkeletons } from "../components/EpisodeCard";
import { Icon } from "../components/Icon";
import { PosterCard } from "../components/PosterCard";
import { ErrorLine, Heading, Skeleton } from "../components/ui";
import { Spotlight } from "../components/Spotlight";
import { LastWatched } from "../components/LastWatched";
import { useAsync } from "../hooks";
import { clockTime, formatLabel } from "../lib";
import { useNav, type Route } from "../nav";
import type { AnimeSummary } from "../types";

const QUICK_CATEGORIES: { id: string; label: string; route: Route }[] = [
  { id: "Action", label: "Action", route: { name: "discover", genre: "Action", title: "Action Anime" } },
  { id: "Fantasy", label: "Fantasy", route: { name: "discover", genre: "Fantasy", title: "Fantasy Anime" } },
  { id: "Isekai", label: "Isekai", route: { name: "discover", tag: "Isekai", title: "Isekai Anime" } },
  { id: "Romance", label: "Romance", route: { name: "discover", genre: "Romance", title: "Romance Anime" } },
  { id: "Comedy", label: "Comedy", route: { name: "discover", genre: "Comedy", title: "Comedy Anime" } },
  { id: "Sci-Fi", label: "Sci-Fi", route: { name: "discover", genre: "Sci-Fi", title: "Sci-Fi Anime" } },
  { id: "Adventure", label: "Adventure", route: { name: "discover", genre: "Adventure", title: "Adventure Anime" } },
  { id: "Shounen", label: "Shounen", route: { name: "discover", tag: "Shounen", title: "Shounen Anime" } },
  { id: "Seinen", label: "Seinen", route: { name: "discover", tag: "Seinen", title: "Seinen Anime" } },
  { id: "Thriller", label: "Thriller", route: { name: "discover", genre: "Thriller", title: "Thriller Anime" } },
  { id: "Slice of Life", label: "Slice of Life", route: { name: "discover", genre: "Slice of Life", title: "Slice of Life Anime" } },
  { id: "Supernatural", label: "Supernatural", route: { name: "discover", genre: "Supernatural", title: "Supernatural Anime" } },
  { id: "Mystery", label: "Mystery", route: { name: "discover", genre: "Mystery", title: "Mystery Anime" } },
  { id: "Horror", label: "Horror", route: { name: "discover", genre: "Horror", title: "Horror Anime" } },
  { id: "Psychological", label: "Psychological", route: { name: "discover", genre: "Psychological", title: "Psychological Anime" } },
  { id: "Sports", label: "Sports", route: { name: "discover", genre: "Sports", title: "Sports Anime" } },
  { id: "Mecha", label: "Mecha", route: { name: "discover", genre: "Mecha", title: "Mecha Anime" } },
  { id: "Drama", label: "Drama", route: { name: "discover", genre: "Drama", title: "Drama Anime" } },
  { id: "Movies", label: "Anime Movies", route: { name: "movies" } },
  { id: "Upcoming", label: "Upcoming", route: { name: "discover", status: "NOT_YET_RELEASED", title: "Upcoming Anime" } },
];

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

/** Ten curated genre and tag shelves fetched in one cached GraphQL call when scrolled near. */
function CategoryShelves() {
  const nav = useNav();
  const shelves = useAsync(() => api.animeCategories(), []);
  if (shelves.error && !shelves.data) return null;
  if (!shelves.data) {
    return (
      <div className="mt-10 flex flex-col gap-10">
        {Array.from({ length: 3 }, (_, i) => (
          <div key={i}>
            <Skeleton className="mb-4 h-7 w-40 rounded-s" />
            <div className="flex gap-4 overflow-hidden">
              {Array.from({ length: 8 }, (_, j) => (
                <div key={j} className="w-[160px] flex-none"><Skeleton className="aspect-[2/3] rounded-l" /></div>
              ))}
            </div>
          </div>
        ))}
      </div>
    );
  }
  return (
    <>
      {shelves.data.map((shelf) => (
        <Carousel
          key={shelf.id}
          title={shelf.title}
          onSeeAll={() =>
            nav.go({
              name: "discover",
              genre: shelf.kind === "genre" ? shelf.value : null,
              tag: shelf.kind === "tag" ? shelf.value : null,
              title: `${shelf.title} Anime`,
            })
          }
        >
          {shelf.items.map((a) => (
            <CarouselItem key={a.id}><PosterCard anime={a} onOpen={() => nav.go({ name: "details", id: a.id })} /></CarouselItem>
          ))}
        </Carousel>
      ))}
    </>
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

        <div className="mt-8">
          <CategoryStrip
            label="Browse anime categories"
            items={QUICK_CATEGORIES}
            active={null}
            onPick={(id) => {
              const found = QUICK_CATEGORIES.find((c) => c.id === id);
              if (found) nav.go(found.route);
            }}
          />
        </div>

        <div className="mt-10 flex gap-10">
          <section className="min-w-0 flex-1">
            <div className="mb-4 flex items-end justify-between">
              <Heading>Latest Episodes</Heading>
              <button onClick={() => nav.tab({ name: "latest" })} className="text-body text-accent hover:underline">View all</button>
            </div>
            {f ? (
              <EpisodeGrid min={190}>
                {f.latest_episodes.slice(0, 12).map(({ anime, airing }) => (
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
              <EpisodeSkeletons count={12} min={190} />
            )}
          </section>
          <section className="w-[360px] flex-none">
            <div className="mb-2 flex items-end justify-between">
              <Heading>Popular Shows</Heading>
              <button onClick={() => nav.go({ name: "discover", sort: "Popularity", title: "Popular Anime" })} className="text-body text-accent hover:underline">See all</button>
            </div>
            {f ? <Ranked items={f.popular} /> : <Skeleton className="h-96" />}
          </section>
        </div>

        {f && (
          <>
            {f.trending.length > 0 && (
              <Carousel title="Trending Now" onSeeAll={() => nav.go({ name: "discover", sort: "Trending", title: "Trending Anime" })}>
                {f.trending.map((a) => (
                  <CarouselItem key={a.id}><PosterCard anime={a} onOpen={() => open(a.id)} /></CarouselItem>
                ))}
              </Carousel>
            )}
            <Carousel title="This Season" tag={f.season_label} onSeeAll={() => nav.go({ name: "discover", status: "RELEASING", sort: "Popularity", title: f.season_label })}>
              {f.this_season.map((a) => (
                <CarouselItem key={a.id}><PosterCard anime={a} onOpen={() => open(a.id)} /></CarouselItem>
              ))}
            </Carousel>
            {f.top_rated.length > 0 && (
              <Carousel title="Top Rated" onSeeAll={() => nav.go({ name: "discover", sort: "Score", title: "Top Rated Anime" })}>
                {f.top_rated.map((a) => (
                  <CarouselItem key={a.id}><PosterCard anime={a} onOpen={() => open(a.id)} /></CarouselItem>
                ))}
              </Carousel>
            )}
            <Carousel title="Recently Updated" onSeeAll={() => nav.go({ name: "discover", status: "RELEASING", sort: "Newest", title: "Recently Updated" })}>
              {f.recently_updated.map((a) => (
                <CarouselItem key={a.id}><PosterCard anime={a} onOpen={() => open(a.id)} /></CarouselItem>
              ))}
            </Carousel>
            {f.movies.length > 0 && (
              <Carousel title="Anime Movies" onSeeAll={() => nav.tab({ name: "movies" })}>
                {f.movies.map((a) => (
                  <CarouselItem key={a.id}><PosterCard anime={a} format={false} onOpen={() => open(a.id)} /></CarouselItem>
                ))}
              </Carousel>
            )}
            {f.upcoming.length > 0 && (
              <Carousel title="Upcoming Anime" onSeeAll={() => nav.go({ name: "discover", status: "NOT_YET_RELEASED", title: "Upcoming Anime" })}>
                {f.upcoming.map((a) => (
                  <CarouselItem key={a.id}><PosterCard anime={a} onOpen={() => open(a.id)} /></CarouselItem>
                ))}
              </Carousel>
            )}
            <LazySection minHeight={480}>
              <CategoryShelves />
            </LazySection>
          </>
        )}
      </div>
    </div>
  );
}
