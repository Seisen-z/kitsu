import { Cover } from "./Cover";
import { useEffect, useRef, useState } from "react";
import { api } from "../api";
import { formatLabel } from "../lib";
import { useNav } from "../nav";
import type { AnimeSummary } from "../types";
import { Icon } from "./Icon";

interface Group {
  title: string;
  items: AnimeSummary[];
}

/** What a page searches: its own kind of titles and nothing else. */
export type SearchScope = "anime" | "animeMovies" | "movies" | "shows";

const SCOPES: Record<SearchScope, { placeholder: string; title: string }> = {
  anime: { placeholder: "Search anime", title: "Anime" },
  animeMovies: { placeholder: "Search anime movies", title: "Anime movies" },
  movies: { placeholder: "Search movies", title: "Movies" },
  shows: { placeholder: "Search TV shows", title: "TV Shows" },
};

/** The search field at the top of a page, centered. Results open in a centered panel over a blurred page. */
export function SearchCenter({ scope }: { scope: SearchScope }) {
  const nav = useNav();
  const input = useRef<HTMLInputElement>(null);
  const [text, setText] = useState("");
  const [open, setOpen] = useState(false);
  const [groups, setGroups] = useState<Group[]>([]);
  const [busy, setBusy] = useState(false);
  const query = text.trim();

  // "/" jumps to the search field from anywhere.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const typing = e.target instanceof HTMLInputElement || e.target instanceof HTMLSelectElement || e.target instanceof HTMLTextAreaElement;
      if (e.key === "/" && !typing) {
        e.preventDefault();
        input.current?.focus();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  // Results update as you type, for anime, movies and TV shows together. Old replies are ignored.
  useEffect(() => {
    if (!query) {
      setGroups([]);
      setBusy(false);
      return;
    }
    let live = true;
    setBusy(true);
    const timer = setTimeout(async () => {
      const found = await (
        scope === "movies" ? api.cinemaCatalog("Movie", "Popular", null, query, 1)
        : scope === "shows" ? api.cinemaCatalog("Series", "Popular", null, query, 1)
        : api.search({ query, season: null, year: null, genre: null, format: scope === "animeMovies" ? "MOVIE" : null, sort: null }, 1)
      ).catch(() => [] as AnimeSummary[]);
      if (!live) return;
      setGroups(found.length > 0 ? [{ title: SCOPES[scope].title, items: found.slice(0, 8) }] : []);
      setBusy(false);
    }, 200);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [query, scope]);

  const close = () => {
    setOpen(false);
    input.current?.blur();
  };
  return (
    // The spacer keeps the page layout still while the search field lifts to the middle of the screen.
    <div className="mx-auto h-11 w-[600px] max-w-full">
      {open && <div onClick={close} className="screen-in fixed inset-x-0 bottom-0 top-9 z-40 bg-scrim/50 backdrop-blur-md" />}
      <form
        onSubmit={(e) => {
          e.preventDefault();
          if (!query) return;
          nav.tab({ name: "search", query });
          close();
        }}
        className={open ? "search-lift fixed left-1/2 top-[16vh] z-50 w-[680px] max-w-[calc(100vw-48px)] -translate-x-1/2" : "relative z-10"}
      >
        <div className={`flex items-center gap-3 rounded-m border bg-field px-4 text-text-muted focus-within:border-accent ${open ? "h-14 border-accent" : "h-11 border-border-card"}`}>
          <Icon name="search" size={open ? 20 : 18} />
          <input
            ref={input}
            aria-label="Search"
            placeholder={SCOPES[scope].placeholder}
            value={text}
            onChange={(e) => {
              setText(e.target.value);
              setOpen(true);
            }}
            onFocus={() => setOpen(true)}
            onKeyDown={(e) => e.key === "Escape" && close()}
            className={`min-w-0 flex-1 bg-transparent text-text outline-none placeholder:text-text-muted ${open ? "text-body-l" : "text-body"}`}
          />
          <kbd className="rounded-bar border border-border-card px-1.5 text-caption text-text-muted">{open ? "Esc" : "/"}</kbd>
        </div>

        {open && query !== "" && (
          <div className="mt-2 max-h-[calc(100vh-16vh-110px)] overflow-y-auto rounded-l border border-border-card bg-raised py-2 shadow-2xl">
            {groups.length === 0 ? (
              <p className="px-5 py-4 text-body text-text-muted">{busy ? "Searching" : "No results"}</p>
            ) : (
              groups.map((g) => (
                <div key={g.title} className="py-1">
                  <div className="px-5 pb-1 pt-2 text-caption font-semibold uppercase tracking-[0.14em] text-text-muted">{g.title}</div>
                  {g.items.map((a) => (
                    <button
                      type="button"
                      key={a.id}
                      onClick={() => {
                        nav.go({ name: "details", id: a.id });
                        close();
                      }}
                      className="flex w-full items-center gap-4 px-5 py-2 text-left transition duration-fast ease-snap hover:bg-selected"
                    >
                      <div className="h-16 w-11 flex-none overflow-hidden rounded-s bg-field">
                        <Cover src={a.cover_url} title={a.title} />
                      </div>
                      <div className="min-w-0 flex-1">
                        <div className="truncate text-body-l font-semibold text-text">{a.title}</div>
                        <div className="truncate text-caption text-text-muted">{[scope === "movies" || scope === "shows" ? null : formatLabel(a.format), a.year, a.genres.slice(0, 2).join(", ")].filter(Boolean).join(" · ")}</div>
                      </div>
                      {a.score !== null && (
                        <span className="flex flex-none items-center gap-1 text-body text-text-soft">
                          <Icon name="star" size={13} /> {(a.score / 10).toFixed(1)}
                        </span>
                      )}
                    </button>
                  ))}
                </div>
              ))
            )}
            {groups.length > 0 && (scope === "anime" || scope === "animeMovies") && (
              <button type="submit" className="mt-1 flex h-11 w-full items-center border-t border-divider px-5 text-body font-medium text-accent-text hover:bg-selected">
                See all results for "{query}"
              </button>
            )}
          </div>
        )}
      </form>
    </div>
  );
}
