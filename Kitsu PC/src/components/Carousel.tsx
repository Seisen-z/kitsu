import { useRef, type ReactNode } from "react";
import { Chip, Heading, IconButton } from "./ui";

interface Props {
  title: string;
  subtitle?: string;
  /** Small tag next to the title, such as "Fall 2026". */
  tag?: string;
  children: ReactNode;
}

/** A titled row of cards that scrolls sideways. The arrows move it by almost one screenful. */
export function Carousel({ title, subtitle, tag, children }: Props) {
  const row = useRef<HTMLDivElement>(null);
  const move = (dir: 1 | -1) => row.current?.scrollBy({ left: dir * row.current.clientWidth * 0.9, behavior: "smooth" });

  return (
    <section className="mt-10">
      <div className="mb-4 flex items-end justify-between gap-4">
        <div>
          <div className="flex items-center gap-3">
            <Heading>{title}</Heading>
            {tag && <Chip>{tag}</Chip>}
          </div>
          {subtitle && <p className="mt-1 text-body text-text-muted">{subtitle}</p>}
        </div>
        <div className="flex gap-2">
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
