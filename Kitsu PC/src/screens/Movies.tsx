import { SearchCenter } from "../components/SearchCenter";
import { useState } from "react";
import { api } from "../api";
import { CategoryStrip } from "../components/Carousel";
import { PosterCard, PosterGrid, PosterSkeletons } from "../components/PosterCard";
import { Empty, ErrorLine, PageHeader, Segmented } from "../components/ui";
import { usePaged } from "../hooks";
import { useNav } from "../nav";
import type { Sort } from "../types";

type Mode = "Popularity" | "Score" | "Newest";
const MODES: { id: Mode; label: string }[] = [
  { id: "Popularity", label: "Popular" },
  { id: "Score", label: "Top rated" },
  { id: "Newest", label: "Newest" },
];

const GENRES = [
  "Action", "Adventure", "Comedy", "Drama", "Fantasy", "Romance", "Sci-Fi",
  "Slice of Life", "Supernatural", "Mystery", "Psychological", "Thriller", "Music", "Mecha",
];

export function Movies() {
  const nav = useNav();
  const [mode, setMode] = useState<Mode>("Popularity");
  const [genre, setGenre] = useState<string | null>(null);
  const list = usePaged(
    (p) => api.search({ query: "", season: null, year: null, genre, format: "MOVIE", sort: mode as Sort }, p),
    [mode, genre],
    24,
  );

  return (
    <div className="p-8">
      <div className="mb-6"><SearchCenter scope="animeMovies" /></div>
      <PageHeader title={genre ? `${genre} Anime Movies` : "Anime Movies"} subtitle="Feature-length anime films">
        <Segmented label="Sort movies" items={MODES} value={mode} onChange={setMode} />
      </PageHeader>
      <div className="mt-5">
        <CategoryStrip
          label="Anime movie genres"
          items={[{ id: "", label: "All genres" }, ...GENRES.map((g) => ({ id: g, label: g }))]}
          active={genre ?? ""}
          onPick={(id) => setGenre(id || null)}
        />
      </div>
      <div className="mt-6">
        {list.items.length === 0 && list.loading ? (
          <PosterSkeletons count={18} dense />
        ) : list.items.length === 0 && !list.error ? (
          <Empty>No movies</Empty>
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
  );
}
