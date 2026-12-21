import { clearAlertCount, useAlertCount } from "../alerts";
import { useDownloads } from "../downloads";
import { useNav, type Route } from "../nav";
import { Icon, type IconName } from "./Icon";

interface Item {
  route: Route;
  label: string;
  icon: IconName;
}

const MAIN: Item[] = [
  { route: { name: "home" }, label: "Home", icon: "home" },
  { route: { name: "movies" }, label: "Anime Movies", icon: "film" },
  { route: { name: "discover" }, label: "Discover", icon: "compass" },
  { route: { name: "random" }, label: "Random", icon: "shuffle" },
  { route: { name: "latest" }, label: "Latest Episodes", icon: "clock" },
  { route: { name: "schedule" }, label: "Schedule", icon: "calendar" },
  { route: { name: "watchlist" }, label: "Watchlist", icon: "bookmark" },
  { route: { name: "downloads" }, label: "Downloads", icon: "download" },
];

const CINEMA: Item[] = [
  { route: { name: "cinema", kind: "Movie" }, label: "Movies", icon: "film" },
  { route: { name: "cinema", kind: "Series" }, label: "TV Shows", icon: "tv" },
];

const MISC: Item[] = [
  { route: { name: "info", page: "faq" }, label: "FAQ", icon: "help" },
  { route: { name: "info", page: "terms" }, label: "Terms of Service", icon: "scale" },
  { route: { name: "info", page: "privacy" }, label: "Privacy Policy", icon: "file" },
  { route: { name: "settings" }, label: "Settings", icon: "settings" },
];

/** Which sidebar item owns the current screen. Details and the player belong to Home. */
function owner(name: Route["name"]): Route["name"] {
  return name === "details" || name === "player" ? "home" : name;
}

function Section({ title, items }: { title: string; items: Item[] }) {
  const nav = useNav();
  const active = owner(nav.route.name);
  const { items: downloads } = useDownloads();
  const ongoingDownloads = downloads.filter((d) => d.state === "starting" || d.state === "downloading").length;
  const unreadAlerts = useAlertCount();
  return (
    <div className="flex flex-col gap-0.5">
      <div className="px-3 pb-1.5 text-caption text-text-muted">{title}</div>
      {items.map(({ route, label, icon }) => {
        const here = nav.route;
        const on =
          route.name === active &&
          (route.name === "info" ? here.name === "info" && here.page === route.page : route.name === "cinema" ? here.name === "cinema" && here.kind === route.kind : true);
        const badge =
          route.name === "downloads"
            ? ongoingDownloads
            : route.name === "latest"
              ? unreadAlerts
              : 0;
        return (
          <button
            key={label}
            onClick={() => {
              if (route.name === "latest") clearAlertCount();
              nav.tab(route);
            }}
            aria-current={on ? "page" : undefined}
            className={`flex h-10 items-center gap-3 rounded-s px-3 text-body transition duration-fast ease-snap hover:opacity-85 active:scale-[0.97] ${
              on ? "bg-selected font-semibold text-text" : "font-medium text-text-muted"
            }`}
          >
            <Icon name={icon} size={18} />
            <span className="flex-1 text-left">{label}</span>
            {badge > 0 && (
              <span className="flex h-5 min-w-5 items-center justify-center rounded-full bg-accent px-1.5 text-[11px] font-bold leading-none text-white tabular-nums">
                {badge > 99 ? "99+" : badge}
              </span>
            )}
          </button>
        );
      })}
    </div>
  );
}

export function Sidebar() {
  return (
    <aside className="flex w-[248px] flex-none flex-col gap-6 border-r border-border bg-surface px-3.5 py-5">
      <div className="flex items-center gap-3 px-1 font-display text-brand font-bold">
        <img src="/logo.png" alt="" width={56} height={56} />
        Kitsu
      </div>
      <Section title="Main" items={MAIN} />
      <Section title="Movies & TV" items={CINEMA} />
      <Section title="Misc" items={MISC} />
    </aside>
  );
}
