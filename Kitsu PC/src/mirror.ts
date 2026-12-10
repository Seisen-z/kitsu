/** The mirror last used for an episode, kept so it opens the same way next time. */
const key = (animeId: number, episode: number) => `mirror-${animeId}-${episode}`;

export const savedMirror = (animeId: number, episode: number): string => localStorage.getItem(key(animeId, episode)) ?? "";

export const saveMirror = (animeId: number, episode: number, magnet: string) => localStorage.setItem(key(animeId, episode), magnet);

/** Sound timings saved by an earlier version are dropped once: the app now lines sound and picture up itself. */
export function forgetOldSoundSync() {
  if (localStorage.getItem("sync-cleared")) return;
  Object.keys(localStorage).filter((k) => k.startsWith("sync-")).forEach((k) => localStorage.removeItem(k));
  localStorage.setItem("sync-cleared", "1");
}
