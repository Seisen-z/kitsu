import { useEffect, useState } from "react";
import { api } from "../api";
import { Icon } from "../components/Icon";
import { PosterCard, PosterGrid, PosterSkeletons } from "../components/PosterCard";
import { Button, Empty, ErrorLine, PageHeader } from "../components/ui";
import { usePaged } from "../hooks";
import { titleCase } from "../lib";
import { useNav } from "../nav";
import type { Filters, Sort } from "../types";

const SEASONS = ["WINTER", "SPRING", "SUMMER", "FALL"];
const FORMATS = ["TV", "TV_SHORT", "MOVIE", "OVA", "ONA", "SPECIAL"];
const GENRES = [
  "Action", "Adventure", "Comedy", "Drama", "Fantasy", "Horror", "Mahou Shoujo", "Mecha", "Music",
  "Mystery", "Psychological", "Romance", "Sci-Fi", "Slice of Life", "Sports", "Supernatural", "Thriller",
];
const SORTS: { id: Sort; label: string }[] = [
  { id: "Popularity", label: "Popularity" },
  { id: "Trending", label: "Trending" },
  { id: "Score", label: "Score" },
  { id: "Newest", label: "Newest" },
  { id: "Title", label: "Title" },
];

const FIELD = "h-10 rounded-s bg-field px-3 text-body text-text outline-none focus-visible:outline-2 focus-visible:outline-accent";

function Select({ name, value, options, onChange }: {
  name: string; value: string | null; options: string[]; onChange: (v: string | null) => void;
}) {
  return (
    <select aria-label={name} value={value ?? ""} onChange={(e) => onChange(e.target.value || null)} className={FIELD}>
      <option value="">{name}</option>
      {options.map((o) => (
        <option key={o} value={o}>{name === "Genre" ? o : titleCase(o)}</option>
      ))}
    </select>
  );
}

/** The Series screen: every show, filtered and sorted. */
export function Search({ initialQuery = "", scope = "anime" }: { initialQuery?: string; scope?: "anime" | "animeMovies" | "movies" | "shows" }) {
  const nav = useNav();
  const isCinemaScope = scope === "movies" || scope === "shows";
  const [filters, setFilters] = useState<Filters>({
    query: initialQuery,
    season: null,
    year: null,
    genre: null,
    format: scope === "animeMovies" ? "MOVIE" : null,
    sort: null,
  });
  const [applied, setApplied] = useState(filters);
  const [showFilters, setShowFilters] = useState(false);

  // Search after the filters settle. A new search starts at page 1.
  useEffect(() => {
    const t = setTimeout(() => setApplied(filters), 300);
    return () => clearTimeout(t);
  }, [filters]);

  const list = usePaged(
    (p) =>
      scope === "movies"
        ? api.cinemaCatalog("Movie", "Popular", null, applied.query, p)
        : scope === "shows"
          ? api.cinemaCatalog("Series", "Popular", null, applied.query, p)
          : api.search(applied, p),
    [applied, scope],
    24,
  );
  const set = <K extends keyof Filters>(k: K, v: Filters[K]) => setFilters((f) => ({ ...f, [k]: v }));
  const active = [filters.season, filters.year, filters.genre, filters.format].filter(Boolean).length;

  return (
    <div className="p-8">
      <PageHeader
        title={applied.query ? `Results for "${applied.query}"` : "Series"}
        subtitle={applied.query ? undefined : "Browse every show"}
      >
        {!isCinemaScope && (
          <>
            <select
              aria-label="Sort"
              value={filters.sort ?? ""}
              onChange={(e) => set("sort", (e.target.value || null) as Sort | null)}
              className={FIELD}
            >
              <option value="">Sort: Default</option>
              {SORTS.map((s) => <option key={s.id} value={s.id}>{s.label}</option>)}
            </select>
            <Button variant="secondary" icon="filter" className="h-10 px-4 text-body" onClick={() => setShowFilters((v) => !v)} aria-expanded={showFilters}>
              Filters{active > 0 ? ` (${active})` : ""}
            </Button>
          </>
        )}
      </PageHeader>

      {showFilters && (
        <div className="mt-4 flex flex-wrap items-center gap-2.5">
          <Select name="Season" value={filters.season} options={SEASONS} onChange={(v) => set("season", v)} />
          <input
            aria-label="Year"
            placeholder="Year"
            inputMode="numeric"
            value={filters.year ?? ""}
            onChange={(e) => {
              const n = parseInt(e.target.value, 10);
              set("year", Number.isFinite(n) && n > 0 ? n : null);
            }}
            className={`${FIELD} w-24 placeholder:text-text-muted`}
          />
          <Select name="Genre" value={filters.genre} options={GENRES} onChange={(v) => set("genre", v)} />
          <Select name="Format" value={filters.format} options={FORMATS} onChange={(v) => set("format", v)} />
          {active > 0 && (
            <button
              onClick={() => setFilters((f) => ({ ...f, season: null, year: null, genre: null, format: null }))}
              className="flex h-10 items-center gap-1.5 px-2 text-body text-text-muted hover:opacity-85"
            >
              <Icon name="close" size={16} /> Clear
            </button>
          )}
        </div>
      )}

      <div className="mt-6">
        {list.items.length === 0 && list.loading ? (
          <PosterSkeletons count={18} dense />
        ) : list.items.length === 0 && !list.error ? (
          <Empty>No results</Empty>
        ) : (
          <PosterGrid dense>
            {list.items.map((a) => (
              <PosterCard key={a.id} anime={a} onOpen={() => nav.go({ name: "details", id: a.id })} />
            ))}
          </PosterGrid>
        )}
        {list.error && <div className="mt-6"><ErrorLine error={list.error} retry={list.retry} /></div>}
        <div ref={list.sentinel} className="h-8" />
      </div>
    </div>
  );
}
