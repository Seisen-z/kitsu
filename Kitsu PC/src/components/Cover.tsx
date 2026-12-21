import { useState } from "react";
import { BlurImg } from "./BlurImg";

/**
 * An image that never shows a broken-image icon. Pictures come through the core's disk cache. When the address is
 * missing or fails it tries `fallback` (for example the show's banner), then shows the title's first letter.
 */
export function Cover({ src, fallback, preview, title, className = "h-full w-full object-cover", lazy = true }: { src: string | null | undefined; fallback?: string | null; preview?: string | null; title: string; className?: string; lazy?: boolean }) {
  const [failed, setFailed] = useState<string[]>([]);
  const next = [src, fallback].find((u): u is string => !!u && !failed.includes(u));
  if (!next) {
    return (
      <div aria-hidden="true" className={`${className} flex items-center justify-center bg-gradient-to-br from-selected to-field font-display text-section font-bold text-text-muted`}>
        {title.trim().charAt(0).toUpperCase()}
      </div>
    );
  }
  return <BlurImg key={next} src={next} preview={preview ?? fallback} lazy={lazy} className={className} onError={() => setFailed((f) => [...f, next])} />;
}
