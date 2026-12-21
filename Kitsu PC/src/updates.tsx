import { check, type Update } from "@tauri-apps/plugin-updater";
import { getVersion } from "@tauri-apps/api/app";
import { useEffect, useMemo, useState } from "react";
import { announce } from "./alerts";
import { api } from "./api";
import { Button } from "./components/ui";

/** Kitsu only looks for updates here. Downloading and installing happen in the update window. */
type State =
  | { phase: "idle" | "checking" | "current" | "failed"; message?: string }
  | { phase: "available"; version: string }
  | { phase: "working"; version: string; percent: number; got: number; total: number; handoff: boolean };

let pending: Update | null = null;
let state: State = { phase: "idle" };
const listeners = new Set<(s: State) => void>();
const set = (next: State) => {
  state = next;
  listeners.forEach((l) => l(next));
};
export const useUpdateState = () => {
  const [s, setS] = useState(state);
  useEffect(() => {
    listeners.add(setS);
    setS(state);
    return () => void listeners.delete(setS);
  }, []);
  return s;
};

/** Looks for a newer GitHub release. It never downloads anything. */
export async function checkForUpdate(): Promise<void> {
  if (state.phase === "checking" || state.phase === "working") return;
  set({ phase: "checking" });
  try {
    const update = await check();
    if (!update) return set({ phase: "current" });
    void pending?.close().catch(() => {});
    pending = update;
    set({ phase: "available", version: update.version });
    void api.getSetting("notified_update_version").catch(() => null).then((seen) => {
      if (seen !== update.version) {
        announce("Kitsu update available", `Version ${update.version} is ready to install.`);
        void api.setSetting("notified_update_version", update.version).catch(() => {});
      }
    });
  } catch (e) {
    set({ phase: "failed", message: e instanceof Error ? e.message : String(e) });
  }
}

/** Downloads the new setup (signature checked by the plugin), then hands over to it to install and reopen Kitsu. */
export async function startUpdate(): Promise<void> {
  const update = pending;
  if (!update || state.phase === "working") return;
  let total = 0;
  let got = 0;
  const show = (handoff = false) =>
    set({
      phase: "working",
      version: update.version,
      percent: total ? Math.min(100, Math.round((got / total) * 100)) : 0,
      got,
      total,
      handoff,
    });
  show();
  try {
    await update.download((event) => {
      if (event.event === "Started") total = event.data.contentLength ?? 0;
      if (event.event === "Progress") {
        got += event.data.chunkLength;
        show();
      }
    });
    show(true);
    await new Promise((r) => setTimeout(r, 600));
    await update.install();
  } catch (e) {
    set({ phase: "failed", message: e instanceof Error ? e.message : String(e) });
  }
}

const COLS = 24;
const ROWS = 8;

/** A block grid that fills in a scattered order as the download progresses. */
function UpdateWindow({ s }: { s: Extract<State, { phase: "working" }> }) {
  const order = useMemo(() => {
    const list = Array.from({ length: COLS * ROWS }, (_, i) => i);
    let seed = 7;
    for (let i = list.length - 1; i > 0; i--) {
      seed = (seed * 1103515245 + 12345) & 0x7fffffff;
      const j = seed % (i + 1);
      [list[i], list[j]] = [list[j], list[i]];
    }
    return list;
  }, []);
  const lit = Math.round((s.percent / 100) * order.length);
  const on = new Set(order.slice(0, lit));
  const mib = (n: number) => (n / 1048576).toFixed(1);
  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-scrim/80 backdrop-blur-sm" role="dialog" aria-label="Updating Kitsu">
      <div className="w-[560px] max-w-[90vw] rounded-xl border border-border-card bg-surface p-8">
        <h2 className="font-display text-section font-semibold">Updating Kitsu to {s.version}</h2>
        <p className="mt-1 text-body-l text-text-muted">
          {s.handoff ? "Download complete. Starting the installer..." : "Downloading the update. Kitsu will restart when it's done."}
        </p>
        <div className="mt-6 grid gap-1" style={{ gridTemplateColumns: `repeat(${COLS}, 1fr)` }}>
          {Array.from({ length: COLS * ROWS }, (_, i) => (
            <i key={i} className={`aspect-square rounded-[3px] transition-colors duration-screen ${on.has(i) ? "bg-accent" : "bg-field"}`} />
          ))}
        </div>
        <div className="mt-4 flex items-baseline justify-between">
          <b className="font-display text-title-m">{s.percent}%</b>
          <span className="text-body text-text-muted">{s.total ? `${mib(s.got)} of ${mib(s.total)} MiB` : `${mib(s.got)} MiB`}</span>
        </div>
      </div>
    </div>
  );
}

/** Mount once: checks shortly after launch and then every few hours, and tells the user when a version exists. */
export function UpdateWatcher() {
  const s = useUpdateState();
  const [hidden, setHidden] = useState<string | null>(null);
  useEffect(() => {
    if (import.meta.env.DEV) return;
    // The setting is read at each check, so turning it off takes effect without a restart.
    const run = () => void api.getSetting("auto_update").then((v) => { if (v !== "off") void checkForUpdate(); }, () => void checkForUpdate());
    const first = window.setTimeout(run, 8000);
    const again = window.setInterval(run, 4 * 3600 * 1000);
    return () => {
      window.clearTimeout(first);
      window.clearInterval(again);
    };
  }, []);
  if (s.phase === "working") return <UpdateWindow s={s} />;
  if (s.phase !== "available" || hidden === s.version) return null;
  return (
    <div className="fixed bottom-6 right-6 z-40 w-[360px] rounded-l border border-border-card bg-raised p-5 shadow-2xl" role="status">
      <div className="font-display text-body-l font-semibold">Kitsu {s.version} is available</div>
      <p className="mt-1 text-body text-text-muted">Update now, or later from Settings.</p>
      <div className="mt-4 flex gap-3">
        <Button className="h-10 px-5" onClick={() => void startUpdate()}>Update now</Button>
        <Button variant="secondary" className="h-10 px-5" onClick={() => setHidden(s.version)}>Later</Button>
      </div>
    </div>
  );
}

/** The version this app is, for the About line. */
export function useAppVersion() {
  const [version, setVersion] = useState("");
  useEffect(() => {
    void getVersion().then(setVersion).catch(() => {});
  }, []);
  return version;
}

/** The two lines of the Updates row in Settings: what is known, and the button. */
export function updateLabel(s: State): string {
  switch (s.phase) {
    case "checking": return "Checking for updates...";
    case "current": return "You're on the latest version.";
    case "available": return `Version ${s.version} is available.`;
    case "working": return `Updating to ${s.version}...`;
    case "failed": return `Couldn't update${s.message ? `: ${s.message}` : "."}`;
    default: return "Kitsu checks for new releases on GitHub.";
  }
}
export function UpdateButton({ s }: { s: State }) {
  const busy = s.phase === "checking" || s.phase === "working";
  return s.phase === "available" ? (
    <Button onClick={() => void startUpdate()}>Update now</Button>
  ) : (
    <Button variant="secondary" disabled={busy} onClick={() => void checkForUpdate()}>Check for updates</Button>
  );
}
