import { useCallback, useEffect, useRef, useState } from "react";
import { toCoreError } from "./api";
import type { CoreError } from "./types";

export interface Async<T> {
  data: T | null;
  error: CoreError | null;
  loading: boolean;
  retry: () => void;
}

/** Runs `load` when `deps` change. Stale replies are ignored. */
export function useAsync<T>(load: () => Promise<T>, deps: unknown[]): Async<T> {
  const [state, setState] = useState<{ data: T | null; error: CoreError | null; loading: boolean }>({
    data: null, error: null, loading: true,
  });
  const [tick, setTick] = useState(0);
  const latest = useRef(0);

  useEffect(() => {
    const id = ++latest.current;
    setState((s) => ({ ...s, error: null, loading: true }));
    load().then(
      (data) => id === latest.current && setState({ data, error: null, loading: false }),
      (e) => id === latest.current && setState((s) => ({ data: s.data, error: toCoreError(e), loading: false })),
    );
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [...deps, tick]);

  const retry = useCallback(() => setTick((t) => t + 1), []);
  return { ...state, retry };
}

export interface Paged<T> {
  items: T[];
  loading: boolean;
  error: CoreError | null;
  /** True when the last page came back short. */
  done: boolean;
  /** Put this ref on an element after the list. Scrolling it into view loads the next page. */
  sentinel: (el: HTMLElement | null) => void;
  retry: () => void;
}

/** A list loaded one page at a time. It restarts from page 1 when `deps` change. */
export function usePaged<T>(fetchPage: (page: number) => Promise<T[]>, deps: unknown[], pageSize: number): Paged<T> {
  const [items, setItems] = useState<T[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<CoreError | null>(null);
  const [done, setDone] = useState(false);
  const fetchRef = useRef(fetchPage);
  fetchRef.current = fetchPage;
  const state = useRef({ page: 0, loading: true, done: false, error: false, run: 0 });
  const element = useRef<HTMLElement | null>(null);
  const observer = useRef<IntersectionObserver | null>(null);

  const load = useCallback((page: number) => {
    const s = state.current;
    const run = ++s.run;
    Object.assign(s, { loading: true, error: false });
    setLoading(true);
    setError(null);
    fetchRef.current(page).then(
      (rows) => {
        if (run !== s.run) return;
        s.page = page;
        s.loading = false;
        s.done = rows.length < pageSize;
        setItems((old) => (page === 1 ? rows : [...old, ...rows]));
        setDone(s.done);
        setLoading(false);
      },
      (e) => {
        if (run !== s.run) return;
        s.loading = false;
        s.error = true;
        setError(toCoreError(e));
        setLoading(false);
      },
    );
  }, [pageSize]);

  const next = useCallback(() => {
    const s = state.current;
    if (!s.loading && !s.done && !s.error) load(s.page + 1);
  }, [load]);

  useEffect(() => {
    state.current.done = false;
    state.current.page = 0;
    setDone(false);
    setItems([]);
    load(1);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, deps);

  const sentinel = useCallback((el: HTMLElement | null) => {
    observer.current?.disconnect();
    element.current = el;
    if (!el) return;
    observer.current = new IntersectionObserver(([e]) => e.isIntersecting && next(), { rootMargin: "600px" });
    observer.current.observe(el);
  }, [next]);

  // A short list can leave the sentinel in view, so the observer never fires again. Check by hand.
  useEffect(() => {
    const el = element.current;
    if (el && !loading && !done && !error && el.getBoundingClientRect().top < window.innerHeight + 600) next();
  }, [items.length, loading, done, error, next]);

  const retry = useCallback(() => {
    const s = state.current;
    s.error = false;
    load(Math.max(1, s.page + 1));
  }, [load]);

  return { items, loading, error, done, sentinel, retry };
}
