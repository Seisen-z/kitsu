import { sizeLabel } from "../lib";

interface Props {
  quality: string;
  mirror: number;
  size: number;
  subtitles: string[];
  selected: boolean;
  onPick: () => void;
}

export function ReleaseRow({ quality, mirror, size, subtitles, selected, onPick }: Props) {
  return (
    <button
      onClick={onPick}
      className={`block w-full rounded-m border px-4 py-3.5 text-left transition duration-fast ease-snap hover:opacity-85 active:scale-[0.97] ${
        selected ? "border-accent bg-raised" : "border-border-card"
      }`}
    >
      <div className="text-body-l font-semibold">
        {quality} · Mirror {mirror}
      </div>
      <div className="mt-1 flex flex-wrap items-center gap-2 text-caption text-text-muted">
        <span>{sizeLabel(size)}</span>
        {subtitles.map((s) => (
          <span key={s} className="rounded-bar border border-border-card px-1.5 py-px font-medium text-text-soft">{s}</span>
        ))}
      </div>
    </button>
  );
}
