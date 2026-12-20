import { SearchCenter } from "../components/SearchCenter";
import { useEffect, useState } from "react";
import { api, cached } from "../api";
import { Carousel, CarouselItem } from "../components/Carousel";
import { Icon } from "../components/Icon";
import { LastWatched } from "../components/LastWatched";
import { Spotlight } from "../components/Spotlight";
import { PosterCard, PosterGrid, PosterSkeletons } from "../components/PosterCard";
import { Empty, ErrorLine, PageHeader, Segmented, Skeleton } from "../components/ui";
import { useAsync, usePaged } from "../hooks";
import { useNav } from "../nav";
import type { AnimeSummary, CinemaKind, CinemaOrder } from "../types";

const ORDERS: { id: CinemaOrder; label: string }[] = [
  { id: "Popular", label: "Popular" },
  { id: "TopRated", label: "Top rated" },
  { id: "Newest", label: "Newest" },
];
const GENRES = [
  "Action", "Adventure", "Animation", "Biography", "Comedy", "Crime", "Documentary", "Drama", "Family", "Fantasy",
  "History", "Horror", "Mystery", "Romance", "Sci-Fi", "Sport", "Thriller", "War", "Western",
];

const FIELD = "h-10 rounded-s bg-field px-3 text-body text-text outline-none focus-visible:outline-2 focus-visible:outline-accent";

const ROWS: { order: CinemaOrder; title: string }[] = [
  { order: "TopRated", title: "Top rated" },
  { order: "Newest", title: "New releases" },
];

/** One row of posters for an order. */
function Row({ kind, order, title }: { kind: CinemaKind; order: CinemaOrder; title: string }) {
  const nav = useNav();
  const list = useAsync(() => api.cinemaCatalog(kind, order, null, null, 1), [kind, order]);
  if (list.error && !list.data) return null;
  return (
    <Carousel title={title}>
      {list.data
        ? list.data.slice(0, 20).map((a) => (
            <CarouselItem key={a.id}><PosterCard anime={a} format={false} onOpen={() => nav.go({ name: "details", id: a.id })} /></CarouselItem>
          ))
        : Array.from({ length: 10 }, (_, i) => <CarouselItem key={i}><Skeleton className="aspect-[2/3] rounded-m" /></CarouselItem>)}
    </Carousel>
  );
}

/** Movies or TV shows that are not anime. */
export function Cinema({ kind }: { kind: CinemaKind }) {
  const nav = useNav();
  const [order, setOrder] = useState<CinemaOrder>("Popular");
  const [genre, setGenre] = useState<string | null>(null);
  const [text, setText] = useState("");
  const [search, setSearch] = useState("");
  const movies = kind === "Movie";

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
        {!browsing && ROWS.map((r) => <Row key={`${kind}-${r.order}`} kind={kind} order={r.order} title={r.title} />)}

        <div className={browsing ? "" : "mt-12"}>
          <PageHeader title={browsing ? (movies ? "Movies" : "TV Shows") : "Browse all"} subtitle={movies ? "Films of every kind" : "Series from around the world"}>
            <label className="flex h-10 items-center gap-2 rounded-s bg-field px-3 text-text-muted focus-within:outline-2 focus-within:outline-accent">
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
              <select aria-label="Genre" value={genre ?? ""} onChange={(e) => setGenre(e.target.value || null)} className={FIELD}>
                <option value="">All genres</option>
                {GENRES.map((g) => <option key={g} value={g}>{g}</option>)}
              </select>
            )}
          </PageHeader>
          {!search && (
            <div className="mt-5">
              <Segmented label="Sort" items={ORDERS} value={order} onChange={setOrder} />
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
