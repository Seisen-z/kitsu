import { getCurrentWindow } from "@tauri-apps/api/window";
import { useEffect, useMemo, useState } from "react";

const BUTTON = "flex h-full w-12 items-center justify-center text-text-muted transition duration-fast ease-snap hover:bg-selected hover:text-text active:scale-[0.97]";

/** The window header. The native one is turned off, so this draws the drag area and the buttons. */
export function Titlebar() {
  const win = useMemo(() => getCurrentWindow(), []);
  const [maximized, setMaximized] = useState(false);

  useEffect(() => {
    let live = true;
    const sync = () => win.isMaximized().then((m) => live && setMaximized(m), () => {});
    void sync();
    const off = win.onResized(sync);
    return () => {
      live = false;
      void off.then((f) => f());
    };
  }, [win]);

  return (
    <header data-tauri-drag-region className="flex h-9 flex-none select-none items-center justify-between border-b border-border bg-surface pl-4">
      <span data-tauri-drag-region className="text-caption font-medium text-text-muted">Kitsu</span>
      <div className="flex h-full">
        <button onClick={() => void win.minimize()} aria-label="Minimize" className={BUTTON}>
          <svg width="12" height="12" viewBox="0 0 12 12" fill="none" stroke="currentColor" strokeWidth="1.5"><path d="M2 6h8" /></svg>
        </button>
        <button onClick={() => void win.toggleMaximize()} aria-label={maximized ? "Restore" : "Maximize"} className={BUTTON}>
          {maximized ? (
            <svg width="12" height="12" viewBox="0 0 12 12" fill="none" stroke="currentColor" strokeWidth="1.5"><rect x="2" y="4" width="6" height="6" /><path d="M4 4V2h6v6H8" /></svg>
          ) : (
            <svg width="12" height="12" viewBox="0 0 12 12" fill="none" stroke="currentColor" strokeWidth="1.5"><rect x="2" y="2" width="8" height="8" /></svg>
          )}
        </button>
        <button onClick={() => void win.close()} aria-label="Close" className={`${BUTTON} hover:!bg-danger hover:!text-text`}>
          <svg width="12" height="12" viewBox="0 0 12 12" fill="none" stroke="currentColor" strokeWidth="1.5"><path d="M2 2l8 8M10 2l-8 8" /></svg>
        </button>
      </div>
    </header>
  );
}
