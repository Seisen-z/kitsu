import { Cover } from "./Cover";
import type { AnimeSummary } from "../types";
import { posterGradient } from "../lib";
import { EdgeBar, Grain } from "./ui";

interface Props {
  anime: AnimeSummary;
  /** Image for the card. Falls back to the banner, then the cover. */
  image?: string | null;
  /** Small label on the top-left of the art, such as an air time or a length. */
  badge?: string;
  /** "Episode 10". */
  label: string;
  /** Second line: the show or the episode title. */
  title: string;
  /** 0 to 1. Hidden when undefined. */
  progress?: number;
  /** Highlights the label, for the episode that is selected. */
  current?: boolean;
  onOpen: () => void;
}

/** A 16:9 card for an episode. */
export function EpisodeCard({ anime, image, badge, label, title, progress, current, onOpen }: Props) {
  const src = image ?? anime.banner_url ?? anime.cover_url;
  const fallback = anime.banner_url ?? anime.cover_url;
  return (
    <button
      onClick={onOpen}
      className="block w-full min-w-0 text-left transition duration-fast ease-snap hover:opacity-85 active:scale-[0.97] focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent"
    >
      <div className="relative aspect-video overflow-hidden rounded-m" style={{ background: posterGradient(anime) }}>
        <Cover src={src} fallback={fallback} preview={anime.cover_url} title={anime.title} className="absolute inset-0 h-full w-full object-cover" />
        <Grain />
        <div className="absolute inset-0 bg-gradient-to-t from-scrim/60 to-transparent to-45%" />
        {badge && (
          <span className="absolute left-2 top-2 rounded-s bg-scrim/65 px-2 py-0.5 text-caption font-semibold backdrop-blur-sm">{badge}</span>
        )}
        {progress !== undefined && <EdgeBar value={progress} height={3} />}
      </div>
      <div className={`mt-2.5 text-caption ${current ? "font-semibold text-accent" : "text-text-muted"}`}>{label}</div>
      <div className="mt-0.5 truncate text-body-l font-medium">{title}</div>
    </button>
  );
}

export function EpisodeGrid({ children, min = 220 }: { children: React.ReactNode; min?: number }) {
  return (
    <div className="grid gap-x-4 gap-y-6" style={{ gridTemplateColumns: `repeat(auto-fill, minmax(${min}px, 1fr))` }}>
      {children}
    </div>
  );
}

export function EpisodeSkeletons({ count = 10, min = 220 }: { count?: number; min?: number }) {
  return (
    <EpisodeGrid min={min}>
      {Array.from({ length: count }, (_, i) => (
        <div key={i} className="aspect-video animate-pulse rounded-m bg-field" />
      ))}
    </EpisodeGrid>
  );
}
