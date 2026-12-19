import { useCallback, useEffect, useRef, useState } from "react";
import { api, toCoreError } from "../api";
import { Icon } from "../components/Icon";
import { PosterCard, PosterGrid, PosterSkeletons } from "../components/PosterCard";
import { Button, Empty, ErrorLine, PageHeader } from "../components/ui";
import { useNav } from "../nav";
import { isCinema } from "../lib";
import type { AnimeSummary, CoreError } from "../types";

/** Everything a studio, company or person worked on. `id` is the title the name was picked from. */
export function Credit({ id, name }: { id: number; name: string }) {
  const nav = useNav();
  const [items, setItems] = useState<AnimeSummary[]>([]);
  const [page, setPage] = useState(0);
  const [more, setMore] = useState(true);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<CoreError | null>(null);
  const runRef = useRef(0);

  const load = useCallback(async (next: number) => {
    const run = ++runRef.current;
    setLoading(true);
    setError(null);
    try {
      const found = await api.creditTitles(id, name, next);
      if (run !== runRef.current) return;
      // A page asked for twice replaces itself rather than repeating.
      setItems((old) => (next === 1 ? found.items : [...old, ...found.items.filter((a) => !old.some((o) => o.id === a.id))]));
      setMore(found.more);
      setPage(next);
    } catch (e) {
      if (run === runRef.current) setError(toCoreError(e));
    } finally {
      if (run === runRef.current) setLoading(false);
    }
  }, [id, name]);

  useEffect(() => {
    void load(1);
    return () => {
      runRef.current += 1;
    };
  }, [load]);

  return (
    <div className="p-8">
      <button onClick={nav.back} aria-label="Back" className="mb-4 flex h-11 w-11 items-center justify-center transition duration-fast ease-snap hover:opacity-85 active:scale-[0.97]">
        <Icon name="back" size={26} />
      </button>
      <PageHeader title={name} subtitle={isCinema({ id }) ? "Movies and TV shows, best known first" : "Anime, most popular first"} />
      {items.length > 0 && (
        <PosterGrid>
          {items.map((a) => (
            <PosterCard key={a.id} anime={a} onOpen={() => nav.go({ name: "details", id: a.id })} />
          ))}
        </PosterGrid>
      )}
      {error && <ErrorLine error={error} retry={() => load(page + 1)} />}
      {loading && items.length === 0 && <PosterSkeletons count={12} />}
      {!loading && !error && items.length === 0 && <Empty>Nothing found for {name}</Empty>}
      {items.length > 0 && more && !error && (
        <div className="mt-8 flex justify-center">
          <Button variant="secondary" disabled={loading} onClick={() => load(page + 1)}>{loading ? "Loading" : "Load more"}</Button>
        </div>
      )}
    </div>
  );
}
