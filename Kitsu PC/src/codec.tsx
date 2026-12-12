import { useCallback, useState } from "react";
import type { Candidate } from "./types";

export const CODECS = ["H.264", "H.265"] as const;
export type Codec = (typeof CODECS)[number];

/** What each format is called on screen: the name and what it means for the viewer. */
export const CODEC_LABEL: Record<Codec, string> = {
  "H.264": "Faster",
  "H.265": "Sharper, a bit slower",
};
const KEY = "kitsu.codec";

/** The codec the user wants, kept between visits. H.264 plays on every PC, so it is the default. */
export function getCodec(): Codec {
  const saved = localStorage.getItem(KEY);
  return saved === "H.265" ? "H.265" : "H.264";
}

export function useCodec(): [Codec, (c: Codec) => void] {
  const [codec, setCodec] = useState<Codec>(getCodec);
  const set = useCallback((c: Codec) => {
    localStorage.setItem(KEY, c);
    setCodec(c);
  }, []);
  return [codec, set];
}

/** Releases of the chosen codec. Lists with no codec info (anime) pass through. When the title has none of the
 * chosen codec, everything it has is shown instead of an empty list. */
export function byCodec(list: Candidate[], codec: Codec): Candidate[] {
  if (!list.some((c) => c.codec)) return list;
  // Releases that do not name a codec stay in the list with the chosen one.
  const chosen = list.filter((c) => c.codec === codec || !c.codec);
  return chosen.length > 0 ? chosen : list;
}

/** A dropdown to pick H.264 or H.265. Shown only when the releases carry a codec. */
export function CodecSelect({ list, codec, onChange }: { list: Candidate[]; codec: Codec; onChange: (c: Codec) => void }) {
  if (!list.some((c) => c.codec)) return null;
  return (
    <label className="flex items-center gap-2 text-caption text-text-muted">
      Playback
      <select
        aria-label="Playback style"
        value={codec}
        onChange={(e) => onChange(e.target.value as Codec)}
        className="h-9 rounded-s bg-field px-2.5 text-body text-text outline-none focus-visible:outline-2 focus-visible:outline-accent"
      >
        {CODECS.map((c) => <option key={c} value={c}>{CODEC_LABEL[c]}</option>)}
      </select>
    </label>
  );
}
