import { createContext, useContext, useState, type ReactNode } from "react";
import type { AnimeSummary, Sort } from "./types";

export type Route =
  | { name: "home" }
  | { name: "search"; query?: string; scope?: "anime" | "animeMovies" | "movies" | "shows" }
  | { name: "watchlist" }
  | { name: "downloads" }
  | { name: "movies" }
  | { name: "cinema"; kind: "Movie" | "Series"; genre?: string | null }
  | { name: "discover"; genre?: string | null; tag?: string | null; format?: string | null; status?: string | null; sort?: Sort | null; title?: string }
  | { name: "latest" }
  | { name: "random" }
  | { name: "schedule" }
  | { name: "credit"; id: number; person: string }
  | { name: "info"; page: "faq" | "terms" | "privacy" }
  | { name: "settings" }
  | { name: "details"; id: number; episode?: number }
  | { name: "player"; anime: AnimeSummary; episode: number; input: string };

interface Nav {
  route: Route;
  /** Open a screen on top of this one. */
  go: (r: Route) => void;
  /** Swap the current screen without growing the history. */
  replace: (r: Route) => void;
  back: () => void;
  /** Switch to a sidebar screen and clear the history. */
  tab: (r: Route) => void;
}

const NavContext = createContext<Nav | null>(null);

export function NavProvider({ children }: { children: ReactNode }) {
  const [stack, setStack] = useState<Route[]>([{ name: "home" }]);
  const nav: Nav = {
    route: stack[stack.length - 1],
    go: (r) => setStack((s) => [...s, r]),
    replace: (r) => setStack((s) => [...s.slice(0, -1), r]),
    back: () => setStack((s) => (s.length > 1 ? s.slice(0, -1) : s)),
    tab: (r) => setStack([r]),
  };
  return <NavContext.Provider value={nav}>{children}</NavContext.Provider>;
}

export function useNav(): Nav {
  const n = useContext(NavContext);
  if (!n) throw new Error("useNav outside NavProvider");
  return n;
}
