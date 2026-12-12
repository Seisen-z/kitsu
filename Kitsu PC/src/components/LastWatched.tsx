import { savedMirror } from "../mirror";
import { Cover } from "./Cover";
import { api } from "../api";
import { useAsync } from "../hooks";
import { episodeName, posterGradient } from "../lib";
import { useNav } from "../nav";
import type { ContinueItem } from "../types";
import { Carousel } from "./Carousel";
import { Icon } from "./Icon";
import { EdgeBar, Grain } from "./ui";

const SHOWN = 8;

/** "12 min left", or "Up next" when nothing has played yet. */
function remaining(c: ContinueItem): string {
  if (c.duration_s <= 0 || c.position_s <= 0) return "Up next";
  const left = Math.max(1, Math.round((c.duration_s - c.position_s) / 60));
  return `${left} min left`;
}

function Card({ item, onOpen }: { item: ContinueItem; onOpen: () => void }) {
  const a = item.anime;
  const src = a.banner_url ?? a.cover_url;
  return (
    <button
      onClick={onOpen}
      className="group block w-[300px] flex-none text-left focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent"
    >
      <div className="relative aspect-video overflow-hidden rounded-m border border-border-card" style={{ background: posterGradient(a) }}>
        <Cover src={src} title={a.title} className="absolute inset-0 h-full w-full object-cover transition duration-controls ease-snap group-hover:scale-[1.04]" />
        <Grain />
        <div className="absolute inset-0 bg-gradient-to-t from-scrim/80 via-transparent to-transparent to-60%" />
        <div className="absolute inset-0 flex items-center justify-center opacity-0 transition duration-fast ease-snap group-hover:opacity-100">
          <span className="flex h-12 w-12 items-center justify-center rounded-m bg-accent text-on-accent"><Icon name="play" size={22} /></span>
        </div>
        <span className="absolute bottom-3 left-3 text-caption font-semibold text-text">{episodeName(a, item.episode)}</span>
        <span className="absolute bottom-3 right-3 text-caption text-text-soft">{remaining(item)}</span>
        {item.duration_s > 0 && <EdgeBar value={item.position_s / item.duration_s} height={3} />}
      </div>
      <div className="mt-2.5 truncate text-body-l font-semibold">{a.title}</div>
    </button>
  );
}

/** The last few titles the user watched, newest first. Hidden when there are none. */
export function LastWatched({ scope }: { scope: "anime" | "movies" | "shows" }) {
  const nav = useNav();
  const list = useAsync(() => api.continueList(SHOWN, scope), [scope]);
  const items = list.data ?? [];
  if (items.length === 0) return null;
  return (
    <Carousel title="Last watched" subtitle="Pick up where you stopped">
      {items.map((c) => (
        <Card key={c.anime.id} item={c} onOpen={() => {
          const saved = savedMirror(c.anime.id, c.episode);
          if (!saved) return nav.go({ name: "details", id: c.anime.id, episode: c.episode });
          // The title's page goes underneath the player, so Back lands there and not on Home.
          nav.go({ name: "details", id: c.anime.id });
          nav.go({ name: "player", anime: c.anime, episode: c.episode, input: saved });
        }} />
      ))}
    </Carousel>
  );
}
