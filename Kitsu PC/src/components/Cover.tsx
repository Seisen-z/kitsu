import { useState } from "react";
import { cached } from "../api";

/**
 * An image that never shows a broken-image icon. Pictures come through the core's disk cache. When the address is
 * missing or fails it tries `fallback` (for example the show's banner), then shows the title's first letter.
 */
export function Cover({ src, fallback, title, className = "h-full w-full object-cover", lazy = true }: { src: string | null | undefined; fallback?: string | null; title: string; className?: string; lazy?: boolean }) {
  const [failed, setFailed] = useState<string[]>([]);
  const next = [src, fallback].find((u): u is string => !!u && !failed.includes(u));
  if (!next) {
    return (
      <div aria-hidden="true" className={`${className} flex items-center justify-center bg-gradient-to-br from-selected to-field font-display text-section font-bold text-text-muted`}>
        {title.trim().charAt(0).toUpperCase()}
      </div>
    );
  }
  return <img src={cached(next)!} alt="" loading={lazy ? "lazy" : undefined} decoding="async" className={className} onError={() => setFailed((f) => [...f, next])} />;
}
