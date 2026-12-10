import { useEffect, type ReactNode } from "react";
import { Icon } from "./Icon";

/** A panel that slides in from the right. Click outside or press Escape to close. */
export function Sheet({ title, onClose, children }: { title: string; onClose: () => void; children: ReactNode }) {
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);

  return (
    <div className="fixed inset-0 z-20 flex justify-end bg-scrim/60" onClick={onClose}>
      <aside
        role="dialog"
        aria-label={title}
        onClick={(e) => e.stopPropagation()}
        className="sheet-in h-full w-[400px] max-w-full overflow-y-auto border-l border-border bg-surface p-6"
      >
        <div className="mb-5 flex items-start justify-between gap-3">
          <h2 className="font-display text-section font-semibold">{title}</h2>
          <button onClick={onClose} aria-label="Close" className="flex h-9 w-9 items-center justify-center text-text-muted transition duration-fast ease-snap hover:opacity-85 active:scale-[0.97]">
            <Icon name="close" size={20} />
          </button>
        </div>
        {children}
      </aside>
    </div>
  );
}
