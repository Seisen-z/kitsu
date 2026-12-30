import { useEffect, useRef, useState, type ReactNode } from "react";
import { Chip, Heading, IconButton } from "./ui";

interface Props {
  title: string;
  subtitle?: string;
  /** Small tag next to the title, such as "Fall 2026". */
  tag?: string;
  /** Optional "See all" action next to the scroll arrows. */
  onSeeAll?: () => void;
  children: ReactNode;
}

/** A titled row of cards that scrolls sideways. The arrows move it by almost one screenful. */
export function Carousel({ title, subtitle, tag, onSeeAll, children }: Props) {
  const row = useRef<HTMLDivElement>(null);
  const move = (dir: 1 | -1) => row.current?.scrollBy({ left: dir * row.current.clientWidth * 0.9, behavior: "smooth" });

  return (
    <section className="mt-10" style={{ contentVisibility: "auto", containIntrinsicSize: "auto 330px" }}>
      <div className="mb-4 flex items-end justify-between gap-4">
        <div>
          <div className="flex items-center gap-3">
            <Heading>{title}</Heading>
            {tag && <Chip>{tag}</Chip>}
          </div>
          {subtitle && <p className="mt-1 text-body text-text-muted">{subtitle}</p>}
        </div>
        <div className="flex items-center gap-2">
          {onSeeAll && (
            <button
              onClick={onSeeAll}
              className="mr-1 text-body font-medium text-accent transition duration-fast ease-snap hover:underline active:scale-[0.97]"
            >
              See all
            </button>
          )}
          <IconButton icon="back" label="Scroll back" onClick={() => move(-1)} />
          <IconButton icon="chevronRight" label="Scroll forward" onClick={() => move(1)} />
        </div>
      </div>
      <div ref={row} className="no-scrollbar flex gap-4 overflow-x-auto scroll-smooth">
        {children}
      </div>
    </section>
  );
}

/** Wraps one card so it keeps a fixed width inside a carousel. */
export function CarouselItem({ children }: { children: ReactNode }) {
  return <div className="w-[160px] flex-none">{children}</div>;
}

/** Horizontal row of selectable category chips. */
export function CategoryStrip({
  items,
  active,
  onPick,
  label = "Categories",
}: {
  items: { id: string; label: string }[];
  active: string | null;
  onPick: (id: string) => void;
  label?: string;
}) {
  return (
    <div role="list" aria-label={label} className="no-scrollbar flex gap-2 overflow-x-auto pb-1">
      {items.map((item) => {
        const on = active === item.id;
        return (
          <button
            key={item.id}
            type="button"
            onClick={() => onPick(item.id)}
            className={`h-9 flex-none rounded-s px-3.5 text-body font-medium transition duration-fast ease-snap active:scale-[0.97] ${
              on
                ? "bg-accent font-semibold text-on-accent"
                : "border border-border-card bg-surface text-text-soft hover:bg-selected hover:text-text"
            }`}
          >
            {item.label}
          </button>
        );
      })}
    </div>
  );
}

/** Mounts children only once the container scrolls near the viewport. Keeps long browse pages fast. */
export function LazySection({ children, minHeight = 320 }: { children: ReactNode; minHeight?: number }) {
  const ref = useRef<HTMLDivElement>(null);
  const [visible, setVisible] = useState(false);

  useEffect(() => {
    const el = ref.current;
    if (!el || visible) return;
    const io = new IntersectionObserver(
      ([entry]) => {
        if (entry.isIntersecting) {
          setVisible(true);
          io.disconnect();
        }
      },
      { rootMargin: "600px" },
    );
    io.observe(el);
    return () => io.disconnect();
  }, [visible]);

  return <div ref={ref} style={visible ? undefined : { minHeight }}>{visible ? children : null}</div>;
}
