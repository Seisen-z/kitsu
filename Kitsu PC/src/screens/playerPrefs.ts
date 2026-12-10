import { useCallback, useEffect, useState } from "react";
import { api } from "../api";

export type Fit = "contain" | "cover" | "fill";
export type SubSize = "small" | "medium" | "large";
export type SubStyle = "outline" | "box";

export interface PlayerPrefs {
  autoNext: boolean;
  autoSkipIntro: boolean;
  autoSkipOutro: boolean;
  fit: Fit;
  volume: number;
  subSize: SubSize;
  subStyle: SubStyle;
}

const DEFAULTS: PlayerPrefs = { autoNext: true, autoSkipIntro: false, autoSkipOutro: false, fit: "contain", volume: 1, subSize: "medium", subStyle: "outline" };
const KEY = "player_prefs";

/** Player settings kept in the core's settings store. */
export function usePlayerPrefs(): [PlayerPrefs, (patch: Partial<PlayerPrefs>) => void] {
  const [prefs, setPrefs] = useState(DEFAULTS);

  useEffect(() => {
    api.getSetting(KEY).then(
      (raw) => {
        try {
          if (raw) setPrefs({ ...DEFAULTS, ...JSON.parse(raw) });
        } catch { /* a bad value falls back to the defaults */ }
      },
      () => {},
    );
  }, []);

  const update = useCallback((patch: Partial<PlayerPrefs>) => {
    setPrefs((old) => {
      const next = { ...old, ...patch };
      void api.setSetting(KEY, JSON.stringify(next)).catch(() => {});
      return next;
    });
  }, []);

  return [prefs, update];
}
