import { useEffect, useRef } from "react";

interface Props {
  /** What is happening now, such as "Connecting". */
  label: string;
  /** Which of the two steps is running: 0 connecting, 1 loading the video. */
  step: 0 | 1;
  title?: string;
  subtitle?: string;
  /** Artwork shown blurred behind everything. */
  image?: string | null;
  /** 0 to 1 once the video is being prepared. */
  percent?: number | null;
  /** Set when a different source is being tried. */
  note?: string | null;
  onCancel?: () => void;
}

const FRAMES = 121;
const COLUMNS = 11;
const SIZE = 172;
const LOOP_MS = 2800;

/** Shown over the player while a video connects and loads. */
export function LogoLoader({ label, step, title, subtitle, image, percent, note, onCancel }: Props) {
  const art = useRef<HTMLDivElement>(null);

  // The sheet holds 121 frames (25 drawn, 96 in between): the fox circles the play button, then rests.
  useEffect(() => {
    const el = art.current;
    if (!el) return;
    if (window.matchMedia("(prefers-reduced-motion: reduce)").matches) return;
    let raf = 0;
    const start = performance.now();
    const draw = (now: number) => {
      const frame = Math.floor((((now - start) % LOOP_MS) / LOOP_MS) * FRAMES);
      el.style.backgroundPosition = `-${(frame % COLUMNS) * SIZE}px -${Math.floor(frame / COLUMNS) * SIZE}px`;
      raf = requestAnimationFrame(draw);
    };
    raf = requestAnimationFrame(draw);
    return () => cancelAnimationFrame(raf);
  }, []);

  return (
    <div className="absolute inset-0 flex flex-col items-center justify-center overflow-hidden bg-bg" role="status" aria-label={label}>
      {image && <img src={image} alt="" className="absolute inset-0 h-full w-full scale-110 object-cover opacity-20" />}
      <div className="absolute inset-0 bg-gradient-to-b from-bg/40 via-bg/70 to-bg" />

      <div ref={art} className="relative" style={{ width: SIZE, height: SIZE, background: `url("/loader-sheet.png") 0 0 / ${COLUMNS * SIZE}px ${COLUMNS * SIZE}px no-repeat` }} />

      <div className="relative mt-6 max-w-[520px] px-8 text-center">
        {title && <div className="line-clamp-1 font-display text-section font-semibold">{title}</div>}
        {subtitle && <div className="mt-1 text-body-l text-text-muted">{subtitle}</div>}
      </div>

      <div className="relative mt-7 text-body-l text-text-soft">
        {step === 0 ? "The fox is sniffing out a source" : percent != null && percent > 0 ? `The fox is bringing it over  ${Math.round(percent * 100)}%` : "The fox is bringing it over"}
      </div>
      <div className="relative mt-4 h-[3px] w-64 overflow-hidden rounded-bar bg-track">
        {step === 1 && percent != null && percent > 0 ? (
          <div className="h-full rounded-bar bg-accent transition-[width] duration-fast ease-snap" style={{ width: `${Math.round(percent * 100)}%` }} />
        ) : (
          <div className="loader-motion h-full w-1/3 rounded-bar bg-accent" style={{ animation: "loader-slide 1.3s ease-in-out infinite" }} />
        )}
      </div>
      <div className="relative mt-3 h-5 text-caption text-text-muted">{note ?? ""}</div>
      {onCancel && (
        <button onClick={onCancel} className="relative mt-4 h-10 rounded-s border border-outline px-5 text-body font-medium transition duration-fast ease-snap hover:opacity-85 active:scale-[0.97]">
          Cancel
        </button>
      )}
    </div>
  );
}
