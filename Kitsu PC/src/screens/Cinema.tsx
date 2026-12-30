import { SearchCenter } from "../components/SearchCenter";
import { useEffect, useState } from "react";
import { api, cached } from "../api";
import { Carousel, CarouselItem, CategoryStrip, LazySection } from "../components/Carousel";
import { Icon } from "../components/Icon";
import { LastWatched } from "../components/LastWatched";
import { Spotlight } from "../components/Spotlight";
import { PosterCard, PosterGrid, PosterSkeletons } from "../components/PosterCard";
import { Dropdown, Empty, ErrorLine, PageHeader, Segmented, Skeleton } from "../components/ui";
import { useAsync, usePaged } from "../hooks";
import { useNav } from "../nav";
import type { AnimeSummary, CinemaKind, CinemaOrder } from "../types";

const ORDERS: { id: CinemaOrder; label: string }[] = [
  { id: "Popular", label: "Popular" },
  { id: "TopRated", label: "Top rated" },
  { id: "Newest", label: "Newest" },
];

const MOVIE_GENRES = [
  "Action", "Adventure", "Animation", "Biography", "Comedy", "Crime", "Documentary", "Drama", "Family", "Fantasy",
  "History", "Horror", "Mystery", "Romance", "Sci-Fi", "Sport", "Thriller", "War", "Western",
];

const SERIES_GENRES = [
  ...MOVIE_GENRES,
  "Reality-TV", "Talk-Show", "Game-Show",
];

const YEARS = ["2026", "2025", "2024", "2023", "2022", "2020", "2019", "2015", "2010", "2000"];

const MOVIE_SHELVES: { title: string; order: CinemaOrder; genre: string | null }[] = [
  { title: "Top Rated", order: "TopRated", genre: null },
  { title: "New Releases", order: "Newest", genre: null },
  { title: "Action", order: "Popular", genre: "Action" },
  { title: "Sci-Fi", order: "Popular", genre: "Sci-Fi" },
  { title: "Comedy", order: "Popular", genre: "Comedy" },
  { title: "Thriller", order: "Popular", genre: "Thriller" },
  { title: "Horror", order: "Popular", genre: "Horror" },
  { title: "Drama", order: "Popular", genre: "Drama" },
  { title: "Animation", order: "Popular", genre: "Animation" },
  { title: "Fantasy", order: "Popular", genre: "Fantasy" },
  { title: "Crime", order: "Popular", genre: "Crime" },
  { title: "Romance", order: "Popular", genre: "Romance" },
  { title: "Adventure", order: "Popular", genre: "Adventure" },
  { title: "Documentary", order: "Popular", genre: "Documentary" },
];

const SERIES_SHELVES: { title: string; order: CinemaOrder; genre: string | null }[] = [
  { title: "Top Rated", order: "TopRated", genre: null },
  { title: "New Releases", order: "Newest", genre: null },
  { title: "Drama", order: "Popular", genre: "Drama" },
  { title: "Crime", order: "Popular", genre: "Crime" },
  { title: "Comedy", order: "Popular", genre: "Comedy" },
  { title: "Action", order: "Popular", genre: "Action" },
  { title: "Sci-Fi", order: "Popular", genre: "Sci-Fi" },
  { title: "Thriller", order: "Popular", genre: "Thriller" },
  { title: "Animation", order: "Popular", genre: "Animation" },
  { title: "Fantasy", order: "Popular", genre: "Fantasy" },
  { title: "Mystery", order: "Popular", genre: "Mystery" },
  { title: "Horror", order: "Popular", genre: "Horror" },
  { title: "Documentary", order: "Popular", genre: "Documentary" },
  { title: "Reality-TV", order: "Popular", genre: "Reality-TV" },
];

/** One row of posters for an order or genre. */
function Row({
  kind,
  order,
  genre,
  title,
  onSeeAll,
}: {
  kind: CinemaKind;
  order: CinemaOrder;
  genre: string | null;
  title: string;
  onSeeAll: () => void;
}) {
  const nav = useNav();
  const list = useAsync(() => api.cinemaCatalog(kind, order, genre, null, 1), [kind, order, genre]);
  if (list.error && !list.data) return null;
  return (
    <Carousel title={title} onSeeAll={onSeeAll}>
      {list.data
        ? list.data.slice(0, 20).map((a) => (
            <CarouselItem key={a.id}><PosterCard anime={a} format={false} onOpen={() => nav.go({ name: "details", id: a.id })} /></CarouselItem>
          ))
        : Array.from({ length: 10 }, (_, i) => <CarouselItem key={i}><Skeleton className="aspect-[2/3] rounded-l" /></CarouselItem>)}
    </Carousel>
  );
}

/** Movies or TV shows that are not anime. */
export function Cinema({ kind, initialGenre = null }: { kind: CinemaKind; initialGenre?: string | null }) {
  const nav = useNav();
  const [order, setOrder] = useState<CinemaOrder>("Popular");
  const [genre, setGenre] = useState<string | null>(initialGenre);
  const [text, setText] = useState("");
  const [search, setSearch] = useState("");
  const movies = kind === "Movie";
  const genres = movies ? MOVIE_GENRES : SERIES_GENRES;
  const shelves = movies ? MOVIE_SHELVES : SERIES_SHELVES;

  // Search once typing pauses.
  useEffect(() => {
    const t = setTimeout(() => setSearch(text.trim()), 300);
    return () => clearTimeout(t);
  }, [text]);

  const list = usePaged((p) => api.cinemaCatalog(kind, order, genre, search || null, p), [kind, order, genre, search], 50);

  const featured = useAsync<AnimeSummary[]>(() => api.cinemaCatalog(kind, "Popular", null, null, 1), [kind]);
  const [backdrop, setBackdrop] = useState<string | null>(null);
  const spotlight = (featured.data ?? []).filter((a) => a.banner_url).slice(0, 6);
  const browsing = !!search || genre !== null || order !== "Popular";

  const quickChips = [
    { id: "", label: "Featured" },
    ...genres.map((g) => ({ id: g, label: g })),
    ...YEARS.slice(0, 5).map((y) => ({ id: y, label: y })),
  ];

  const openCategory = (nextOrder: CinemaOrder, nextGenre: string | null) => {
    setOrder(nextOrder);
    setGenre(nextGenre);
    setText("");
    setSearch("");
  };

  return (
    <div className="relative p-8">
      {/* The current spotlight, blurred and faded out, fills the top of the page, as on Home. */}
      {backdrop && !browsing && (
        <div className="pointer-events-none absolute inset-x-0 top-0 h-[560px] overflow-hidden">
          <img key={backdrop} src={cached(backdrop)!} alt="" className="screen-in h-full w-full scale-125 object-cover opacity-40 blur-3xl" />
          <div className="absolute inset-0 bg-gradient-to-b from-transparent to-bg" />
        </div>
      )}
      <div className="relative">
        <div className="mb-6"><SearchCenter scope={movies ? "movies" : "shows"} /></div>
        {!browsing && (spotlight.length > 0 ? <Spotlight items={spotlight} onActive={(a) => setBackdrop(a.banner_url ?? a.cover_url)} /> : <Skeleton className="h-[380px] rounded-xl" />)}
        {!browsing && <LastWatched scope={movies ? "movies" : "shows"} />}

        <div className={browsing ? "mb-6" : "mt-8"}>
          <CategoryStrip
            label={movies ? "Movie categories" : "TV show categories"}
            items={quickChips}
            active={browsing ? (genre ?? "") : ""}
            onPick={(id) => {
              if (!id) {
                openCategory("Popular", null);
              } else {
                setGenre(id);
                setText("");
                setSearch("");
              }
            }}
          />
        </div>

        {!browsing && shelves.map((s, idx) => (
          idx < 2 ? (
            <Row
              key={`${kind}-${s.title}`}
              kind={kind}
              order={s.order}
              genre={s.genre}
              title={s.title}
              onSeeAll={() => openCategory(s.order, s.genre)}
            />
          ) : (
            <LazySection key={`${kind}-${s.title}`}>
              <Row
                kind={kind}
                order={s.order}
                genre={s.genre}
                title={s.title}
                onSeeAll={() => openCategory(s.order, s.genre)}
              />
            </LazySection>
          )
        ))}

        <div className={browsing ? "" : "mt-12"}>
          <PageHeader
            title={browsing ? (genre ? `${genre} ${movies ? "Movies" : "TV Shows"}` : (movies ? "Movies" : "TV Shows")) : "Browse all"}
            subtitle={movies ? "Films of every kind" : "Series from around the world"}
          >
            <label className="flex h-10 items-center gap-2 rounded-s border border-border-card bg-surface px-3 text-text-muted transition duration-fast ease-snap focus-within:border-accent">
              <Icon name="search" size={16} />
              <input
                aria-label={movies ? "Search movies" : "Search TV shows"}
                placeholder={movies ? "Search movies" : "Search TV shows"}
                value={text}
                onChange={(e) => setText(e.target.value)}
                className="w-52 bg-transparent text-body text-text outline-none placeholder:text-text-muted"
              />
            </label>
            {!search && (
              <Dropdown
                label="Genre or year"
                placeholder="All categories"
                value={genre}
                align="right"
                icon="filter"
                groups={[
                  { label: "Genres", options: genres.map((g) => ({ value: g, label: g })) },
                  { label: "Year", options: YEARS.map((y) => ({ value: y, label: y })) },
                ]}
                onChange={setGenre}
              />
            )}
          </PageHeader>
          {!search && (
            <div className="mt-5 flex items-center gap-3">
              <Segmented label="Sort" items={ORDERS} value={order} onChange={setOrder} />
              {browsing && (
                <button
                  onClick={() => openCategory("Popular", null)}
                  className="flex h-10 items-center gap-1.5 rounded-s px-3 text-body text-text-muted transition duration-fast ease-snap hover:bg-field hover:text-text"
                >
                  <Icon name="close" size={16} /> Reset
                </button>
              )}
            </div>
          )}

          <div className="mt-6">
            {list.items.length === 0 && list.loading ? (
              <PosterSkeletons count={18} dense />
            ) : list.items.length === 0 && !list.error ? (
              <Empty>{search ? "No results" : "Nothing here"}</Empty>
            ) : (
              <PosterGrid dense>
                {list.items.map((a) => (
                  <PosterCard key={a.id} anime={a} format={false} onOpen={() => nav.go({ name: "details", id: a.id })} />
                ))}
              </PosterGrid>
            )}
            {list.error && <div className="mt-6"><ErrorLine error={list.error} retry={list.retry} /></div>}
            <div ref={list.sentinel} className="h-8" />
          </div>
        </div>
      </div>
    </div>
  );
}
