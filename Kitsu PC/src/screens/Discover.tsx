import { useState } from "react";
import { api } from "../api";
import { CategoryStrip } from "../components/Carousel";
import { Icon } from "../components/Icon";
import { PosterCard, PosterGrid, PosterSkeletons } from "../components/PosterCard";
import { Dropdown, Empty, ErrorLine, PageHeader, Segmented } from "../components/ui";
import { usePaged } from "../hooks";
import { titleCase } from "../lib";
import { useNav } from "../nav";
import type { Sort } from "../types";

const MODES: { id: Sort; label: string }[] = [
  { id: "Popularity", label: "Popular" },
  { id: "Trending", label: "Trending" },
  { id: "Score", label: "Top rated" },
  { id: "Newest", label: "Newest" },
];

const GENRES = [
  "Action", "Adventure", "Comedy", "Drama", "Fantasy", "Horror", "Mahou Shoujo", "Mecha", "Music",
  "Mystery", "Psychological", "Romance", "Sci-Fi", "Slice of Life", "Sports", "Supernatural", "Thriller",
];

const THEMES = [
  "Isekai", "Shounen", "Seinen", "Shoujo", "Dark Fantasy", "Martial Arts", "School", "Magic",
  "Demons", "Cyberpunk", "Time Manipulation", "Survival", "Revenge", "Historical", "Post-Apocalyptic", "Space", "Samurai",
];

const FORMATS = ["TV", "MOVIE", "OVA", "ONA", "TV_SHORT", "SPECIAL"];
const SEASONS = ["WINTER", "SPRING", "SUMMER", "FALL"];
const STATUSES: { id: string; label: string }[] = [
  { id: "RELEASING", label: "Airing" },
  { id: "FINISHED", label: "Completed" },
  { id: "NOT_YET_RELEASED", label: "Upcoming" },
];

const INPUT = "h-10 rounded-s border border-border-card bg-surface px-3 text-body text-text outline-none transition duration-fast ease-snap focus-visible:border-accent";

interface Props {
  initialGenre?: string | null;
  initialTag?: string | null;
  initialFormat?: string | null;
  initialStatus?: string | null;
  initialSort?: Sort | null;
  initialTitle?: string;
}

export function Discover({
  initialGenre = null,
  initialTag = null,
  initialFormat = null,
  initialStatus = null,
  initialSort = null,
  initialTitle,
}: Props) {
  const nav = useNav();
  const [mode, setMode] = useState<Sort>(initialSort ?? "Popularity");
  const [genre, setGenre] = useState<string | null>(initialGenre);
  const [tag, setTag] = useState<string | null>(initialTag);
  const [format, setFormat] = useState<string | null>(initialFormat);
  const [status, setStatus] = useState<string | null>(initialStatus);
  const [season, setSeason] = useState<string | null>(null);
  const [yearText, setYearText] = useState("");
  const parsedYear = parseInt(yearText, 10);
  const year = yearText.length === 4 && Number.isFinite(parsedYear) && parsedYear >= 1950 ? parsedYear : null;

  const list = usePaged(
    (p) => api.search({ query: "", season, year, genre, tag, status, format, sort: mode }, p),
    [mode, genre, tag, format, status, season, year],
    24,
  );

  const hasFilters = !!(genre || tag || format || status || season || year);
  const heading = genre ?? tag ?? initialTitle ?? "Discover";
  const subtitle = [
    genre && tag ? `${genre} · ${tag}` : null,
    format ? titleCase(format) : null,
    status ? STATUSES.find((s) => s.id === status)?.label : null,
    season ? titleCase(season) : null,
    year,
  ]
    .filter(Boolean)
    .join(" · ") || "Explore anime by genre, theme, format and status";

  const clear = () => {
    setGenre(null);
    setTag(null);
    setFormat(null);
    setStatus(null);
    setSeason(null);
    setYearText("");
  };

  return (
    <div className="p-8">
      <PageHeader title={heading} subtitle={subtitle}>
        <Segmented label="Sort shows" items={MODES} value={mode} onChange={setMode} />
      </PageHeader>

      <div className="mt-6 flex flex-col gap-3">
        <CategoryStrip
          label="Genres"
          items={[{ id: "", label: "All genres" }, ...GENRES.map((g) => ({ id: g, label: g }))]}
          active={genre ?? ""}
          onPick={(id) => setGenre(id || null)}
        />
        <CategoryStrip
          label="Themes"
          items={[{ id: "", label: "All themes" }, ...THEMES.map((t) => ({ id: t, label: t }))]}
          active={tag ?? ""}
          onPick={(id) => setTag(id || null)}
        />
        <div className="flex flex-wrap items-center gap-2.5 pt-1">
          <Dropdown
            label="Status"
            placeholder="All statuses"
            value={status}
            options={STATUSES.map((s) => ({ value: s.id, label: s.label }))}
            onChange={setStatus}
          />
          <Dropdown
            label="Format"
            placeholder="All formats"
            value={format}
            options={FORMATS.map((f) => ({ value: f, label: titleCase(f) }))}
            onChange={setFormat}
          />
          <Dropdown
            label="Season"
            placeholder="All seasons"
            value={season}
            options={SEASONS.map((s) => ({ value: s, label: titleCase(s) }))}
            onChange={setSeason}
          />
          <input
            aria-label="Year"
            placeholder="Year"
            inputMode="numeric"
            maxLength={4}
            value={yearText}
            onChange={(e) => setYearText(e.target.value.replace(/\D/g, ""))}
            className={`${INPUT} w-24 placeholder:text-text-muted`}
          />
          {hasFilters && (
            <button
              onClick={clear}
              className="flex h-10 items-center gap-1.5 rounded-s px-3 text-body text-text-muted transition duration-fast ease-snap hover:bg-field hover:text-text"
            >
              <Icon name="close" size={16} /> Clear filters
            </button>
          )}
        </div>
      </div>

      <div className="mt-6">
        {list.items.length === 0 && list.loading ? (
          <PosterSkeletons count={18} dense />
        ) : list.items.length === 0 && !list.error ? (
          <Empty>No shows match those filters</Empty>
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
