import { useState } from "react";
import { cached } from "../api";

/** The small copy of a picture that its host offers, or null when there is none (AniList banners, episode stills). */
export function previewOf(url: string | null | undefined): string | null {
  if (!url) return null;
  const small = url
    .replace(/\/anime\/cover\/(large|medium)\//, "/anime/cover/small/")
    .replace(/(images\.metahub\.space\/(poster|background))\/(large|medium)\//, "$1/small/");
  return small === url ? null : small;
}

/** Full pictures already shown once, so they are not blurred again. */
const loaded = new Set<string>();

/**
 * A picture that shows a small blurred copy of itself until the full one has arrived. `preview` is another picture of
 * the same title to use when `src` has no small copy. The full picture is only asked for once the small one is in,
 * so lazy pictures stay lazy.
 */
export function BlurImg({ src, preview, className = "", lazy, onError }: { src: string; preview?: string | null; className?: string; lazy?: boolean; onError?: () => void }) {
  const [ready, setReady] = useState<string | null>(null);
  const [noPreview, setNoPreview] = useState<string | null>(null);
  const full = cached(src)!;
  const small = noPreview === src ? null : cached(previewOf(src) ?? previewOf(preview));
  const blurred = !!small && ready !== src && !loaded.has(src);
  const load = () => {
    const image = new Image();
    image.onload = () => { loaded.add(src); setReady(src); };
    image.onerror = () => onError?.();
    image.src = full;
  };
  return (
    <img
      src={blurred ? small : full}
      alt=""
      loading={lazy ? "lazy" : undefined}
      decoding="async"
      className={`${className} ${blurred ? "blur-md" : ""}`}
      onLoad={blurred ? load : () => loaded.add(src)}
      onError={() => (blurred ? setNoPreview(src) : onError?.())}
    />
  );
}
