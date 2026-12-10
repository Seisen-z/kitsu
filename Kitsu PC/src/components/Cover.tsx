import { useState } from "react";

/** An image that never shows a broken-image icon. When the address is missing or fails, it shows the title's first letter. */
export function Cover({ src, title, className = "h-full w-full object-cover", lazy = true }: { src: string | null | undefined; title: string; className?: string; lazy?: boolean }) {
  const [failed, setFailed] = useState<string | null>(null);
  if (!src || failed === src) {
    return (
      <div aria-hidden="true" className={`${className} flex items-center justify-center bg-gradient-to-br from-selected to-field font-display text-section font-bold text-text-muted`}>
        {title.trim().charAt(0).toUpperCase()}
      </div>
    );
  }
  return <img src={src} alt="" loading={lazy ? "lazy" : undefined} className={className} onError={() => setFailed(src)} />;
}
