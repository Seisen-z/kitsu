import { Cover } from "./Cover";
import { memo, type ReactNode } from "react";
import type { AnimeSummary } from "../types";
import { formatLabel, posterGradient } from "../lib";
import { EdgeBar } from "./ui";

interface Props {
  anime: AnimeSummary;
  /** Text on the bottom-left of the art, such as "Ep 5" or "Sequel". */
  badge?: string;
  /** 0 to 1. Hidden when undefined. */
  progress?: number;
  /** Show the format (TV, ONA, Movie) on the top-right of the art. */
  format?: boolean;
  /** Show the whole title on as many lines as it needs, instead of cutting it off. */
  fullTitle?: boolean;
  onOpen: () => void;
}

export const PosterCard = memo(function PosterCard({ anime, badge, progress, format = true, fullTitle = false, onOpen }: Props) {
  const kind = format ? formatLabel(anime.format) : null;
  return (
    <button
      onClick={onOpen}
      className="block w-full min-w-0 text-left transition duration-fast ease-snap hover:opacity-85 active:scale-[0.97] focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent"
    >
      <div className="relative aspect-[2/3] overflow-hidden rounded-l" style={{ background: posterGradient(anime) }}>
        <Cover src={anime.cover_url} title={anime.title} className="absolute inset-0 h-full w-full object-cover" />
        <div className="absolute inset-0 bg-gradient-to-t from-scrim/70 to-transparent to-50%" />
        {kind && (
          <span className="absolute right-1.5 top-1.5 rounded-s bg-scrim/65 px-2 py-0.5 text-caption font-semibold backdrop-blur-sm">{kind}</span>
        )}
        {badge && <div className="absolute bottom-3 left-2.5 text-caption font-semibold">{badge}</div>}
        {progress !== undefined && <EdgeBar value={progress} />}
      </div>
      <div className={`mt-2 text-body font-semibold ${fullTitle ? "" : "truncate"}`}>{anime.title}</div>
      {anime.title_romaji && <div className={`text-caption text-text-muted ${fullTitle ? "" : "truncate"}`}>{anime.title_romaji}</div>}
    </button>
  );
});

/** `dense` fits about twice as many posters per row, for Browse and Discover. */
export function PosterGrid({ children, dense = false }: { children: ReactNode; dense?: boolean }) {
  return (
    <div className={`grid gap-x-4 gap-y-6 ${dense ? "grid-cols-[repeat(auto-fill,minmax(128px,1fr))]" : "grid-cols-[repeat(auto-fill,minmax(160px,1fr))]"}`}>
      {children}
    </div>
  );
}

export function PosterSkeletons({ count = 6, dense = false }: { count?: number; dense?: boolean }) {
  return (
    <PosterGrid dense={dense}>
      {Array.from({ length: count }, (_, i) => (
        <div key={i} className="aspect-[2/3] animate-pulse rounded-l bg-field" />
      ))}
    </PosterGrid>
  );
}
