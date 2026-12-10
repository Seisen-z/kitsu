import { SearchCenter } from "../components/SearchCenter";
import { useState } from "react";
import { api } from "../api";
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

export function Movies() {
  const nav = useNav();
  const [mode, setMode] = useState<Mode>("Popularity");
  const list = usePaged(
    (p) => api.search({ query: "", season: null, year: null, genre: null, format: "MOVIE", sort: mode as Sort }, p),
    [mode],
    24,
  );

  return (
    <div className="p-8">
      <div className="mb-6"><SearchCenter scope="animeMovies" /></div>
      <PageHeader title="Movies" subtitle="Anime films">
        <Segmented label="Sort movies" items={MODES} value={mode} onChange={setMode} />
      </PageHeader>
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
