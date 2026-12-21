import { BlurImg } from "./BlurImg";
interface Props {
  /** What is happening now, such as "Connecting". */
  label: string;
  /** Which of the two steps is running: 0 connecting, 1 loading the video. */
  step: 0 | 1;
  title?: string;
  subtitle?: string;
  /** Artwork behind everything: blurred at first, sharp once it has loaded. */
  image?: string | null;
  /** Stands in while `image` loads, when `image` has no small copy. */
  preview?: string | null;
  /** Not shown: kept so callers do not change. */
  percent?: number | null;
  /** Set when a different source is being tried. */
  note?: string | null;
  onCancel?: () => void;
}

/** Shown over the player while a video connects and loads: a plain spinner, the title and a cancel button. */
export function LogoLoader({ label, step, title, subtitle, image, preview, note, onCancel }: Props) {
  return (
    <div className="absolute inset-0 flex flex-col items-center justify-center overflow-hidden bg-bg" role="status" aria-label={label}>
      {image && <BlurImg key={image} src={image} preview={preview} className="absolute inset-0 h-full w-full scale-110 object-cover opacity-70" />}
      <div className="absolute inset-0 bg-gradient-to-b from-bg/20 via-bg/50 to-bg/90" />

      <div className="relative h-12 w-12 animate-spin rounded-full border-[3px] border-track border-t-accent" />

      <div className="relative mt-6 max-w-[520px] px-8 text-center">
        {title && <div className="line-clamp-1 font-display text-section font-semibold">{title}</div>}
        {subtitle && <div className="mt-1 text-body-l text-text-muted">{subtitle}</div>}
      </div>

      <div className="relative mt-4 text-body-l text-text-soft">{step === 0 ? "Connecting" : "Loading video"}</div>
      <div className="relative mt-2 h-5 text-caption text-text-muted">{note ?? ""}</div>
      {onCancel && (
        <button onClick={onCancel} className="relative mt-4 h-10 rounded-s border border-outline px-5 text-body font-medium transition duration-fast ease-snap hover:opacity-85 active:scale-[0.97]">
          Cancel
        </button>
      )}
    </div>
  );
}
