import { useRef, type ReactNode } from "react";
import { Icon, type IconName } from "../Icon";

/** The floating panel that opens above a control button. */
export function Popover({ children, width = 300 }: { children: ReactNode; width?: number }) {
  return (
    <div
      className="sheet-in absolute bottom-full right-0 z-10 mb-3 max-h-[60vh] overflow-y-auto rounded-m border border-border-card bg-raised py-1.5 text-body"
      style={{ width }}
      onClick={(e) => e.stopPropagation()}
    >
      {children}
    </div>
  );
}

export function PopoverTitle({ children, onBack }: { children: ReactNode; onBack?: () => void }) {
  return (
    <div className="flex items-center gap-2 border-b border-divider px-4 pb-2.5 pt-2 font-semibold">
      {onBack && (
        <button onClick={onBack} aria-label="Back" className="-ml-1.5 flex h-7 w-7 items-center justify-center">
          <Icon name="back" size={18} />
        </button>
      )}
      {children}
    </div>
  );
}

interface RowProps {
  icon?: IconName;
  label: string;
  value?: string;
  /** Shows a check mark. */
  checked?: boolean;
  /** Shows an arrow, for rows that open a sub menu. */
  more?: boolean;
  hint?: string;
  onClick?: () => void;
}

export function Row({ icon, label, value, checked, more, hint, onClick }: RowProps) {
  return (
    <button onClick={onClick} className="flex h-11 w-full items-center gap-3 px-4 text-left hover:bg-selected">
      {icon ? <Icon name={icon} size={18} /> : <span className="flex w-[18px] justify-center">{checked && <Icon name="check" size={16} />}</span>}
      <span className="flex-1 truncate">{label}</span>
      {value && <span className="text-text-muted">{value}</span>}
      {hint && <kbd className="font-sans text-caption text-text-muted">{hint}</kbd>}
      {more && <Icon name="chevronRight" size={16} />}
    </button>
  );
}

export function Switch({ label, on, onChange }: { label: string; on: boolean; onChange: (v: boolean) => void }) {
  return (
    <button role="switch" aria-checked={on} onClick={() => onChange(!on)} className="flex h-11 w-full items-center gap-3 px-4 text-left hover:bg-selected">
      <span className="flex-1">{label}</span>
      <span className={`flex h-5 w-9 items-center rounded-bar px-0.5 transition duration-fast ease-snap ${on ? "bg-accent" : "bg-track-player"}`}>
        <span className={`h-4 w-4 rounded-bar bg-text transition duration-fast ease-snap ${on ? "translate-x-4" : ""}`} />
      </span>
    </button>
  );
}

/** Pick one of a few options in a single row. */
export function Choice<T extends string>({ label, items, value, onChange }: {
  label: string; items: { id: T; label: string }[]; value: T; onChange: (v: T) => void;
}) {
  return (
    <div className="flex h-11 items-center justify-between gap-3 px-4">
      <span>{label}</span>
      <div className="flex gap-1 rounded-s bg-field p-0.5">
        {items.map((i) => (
          <button
            key={i.id}
            onClick={() => onChange(i.id)}
            aria-pressed={i.id === value}
            className={`h-7 rounded-bar px-2.5 text-caption font-medium ${i.id === value ? "bg-selected text-text" : "text-text-muted"}`}
          >
            {i.label}
          </button>
        ))}
      </div>
    </div>
  );
}

/** A horizontal 0 to 1 slider you can drag. */
export function Slider({ value, onChange, label, className = "" }: {
  value: number; onChange: (v: number) => void; label: string; className?: string;
}) {
  const box = useRef<HTMLDivElement>(null);
  const at = (clientX: number) => {
    const r = box.current!.getBoundingClientRect();
    onChange(Math.max(0, Math.min(1, (clientX - r.left) / r.width)));
  };
  return (
    <div
      ref={box}
      role="slider"
      aria-label={label}
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={Math.round(value * 100)}
      className={`flex h-9 cursor-pointer items-center ${className}`}
      onPointerDown={(e) => { e.currentTarget.setPointerCapture(e.pointerId); at(e.clientX); }}
      onPointerMove={(e) => e.buttons === 1 && at(e.clientX)}
    >
      <div className="relative h-1 w-full rounded-bar bg-track-player">
        <div className="h-full rounded-bar bg-text" style={{ width: `${value * 100}%` }} />
        <div className="absolute top-1/2 h-3.5 w-3.5 -translate-x-1/2 -translate-y-1/2 rounded-bar bg-text" style={{ left: `${value * 100}%` }} />
      </div>
    </div>
  );
}

export function ControlButton({ icon, label, onClick, active, size = 24 }: {
  icon: IconName; label: string; onClick: () => void; active?: boolean; size?: number;
}) {
  return (
    <button
      onClick={onClick}
      aria-label={label}
      title={label}
      className={`flex h-11 w-11 items-center justify-center rounded-m transition duration-fast ease-snap hover:opacity-85 active:scale-[0.97] ${active ? "bg-selected" : ""}`}
    >
      <Icon name={icon} size={size} />
    </button>
  );
}
