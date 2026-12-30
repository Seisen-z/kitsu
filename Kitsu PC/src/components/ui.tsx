import { useEffect, useRef, useState, type ButtonHTMLAttributes, type ReactNode } from "react";
import type { CoreError } from "../types";
import { Icon, type IconName } from "./Icon";

/** The grain texture shared by every gradient. The filter is defined once in App. */
export function Grain() {
  return (
    <svg aria-hidden="true" className="pointer-events-none absolute inset-0 h-full w-full opacity-[0.16] mix-blend-overlay">
      <rect width="100%" height="100%" filter="url(#grain)" />
    </svg>
  );
}

export function GrainFilter() {
  return (
    <svg width="0" height="0" className="absolute" aria-hidden="true">
      <filter id="grain">
        <feTurbulence type="fractalNoise" baseFrequency=".8" numOctaves="2" stitchTiles="stitch" />
        <feColorMatrix values="0 0 0 0 1 0 0 0 0 1 0 0 0 0 1 0 0 0 .7 0" />
      </filter>
    </svg>
  );
}

interface ButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  variant?: "primary" | "secondary";
  icon?: IconName;
  children: ReactNode;
}

export function Button({ variant = "primary", icon, children, className = "", ...rest }: ButtonProps) {
  const look =
    variant === "primary"
      ? "bg-accent text-on-accent font-semibold"
      : "border border-outline text-text font-medium";
  return (
    <button
      {...rest}
      className={`flex h-12 items-center gap-2 rounded-m px-6 text-body-l transition duration-fast ease-snap hover:opacity-85 active:scale-[0.97] disabled:opacity-40 disabled:active:scale-100 ${look} ${className}`}
    >
      {icon && <Icon name={icon} size={16} />}
      {children}
    </button>
  );
}

/** A small square button with an icon, such as the carousel arrows. */
export function IconButton({ icon, label, onClick, className = "" }: { icon: IconName; label: string; onClick: () => void; className?: string }) {
  return (
    <button
      onClick={onClick}
      aria-label={label}
      className={`flex h-9 w-9 items-center justify-center rounded-s border border-border-card text-text-muted transition duration-fast ease-snap hover:opacity-85 active:scale-[0.97] ${className}`}
    >
      <Icon name={icon} size={18} />
    </button>
  );
}

/** A 0 to 1 progress bar drawn along the bottom edge of its parent. */
export function EdgeBar({ value, height = 4 }: { value: number; height?: number }) {
  return (
    <div className="absolute inset-x-0 bottom-0 bg-track" style={{ height }}>
      <div className="h-full bg-accent" style={{ width: `${Math.round(value * 100)}%` }} />
    </div>
  );
}

export function Bar({ value, height = 4, className = "" }: { value: number; height?: number; className?: string }) {
  return (
    <div className={`rounded-bar bg-track ${className}`} style={{ height }}>
      <div className="h-full rounded-bar bg-accent" style={{ width: `${Math.round(value * 100)}%` }} />
    </div>
  );
}

export function Heading({ children, className = "" }: { children: ReactNode; className?: string }) {
  return <h2 className={`font-display text-section font-semibold ${className}`}>{children}</h2>;
}

/** Title and one line under it. Actions sit on the right. */
export function PageHeader({ title, subtitle, children }: { title: string; subtitle?: string; children?: ReactNode }) {
  return (
    <header className="flex items-start justify-between gap-6">
      <div>
        <h1 className="font-display text-title-l font-bold">{title}</h1>
        {subtitle && <p className="mt-1.5 text-body-l text-text-muted">{subtitle}</p>}
      </div>
      {children && <div className="flex flex-none items-center gap-2.5">{children}</div>}
    </header>
  );
}

export function Chip({ children }: { children: ReactNode }) {
  return <span className="inline-flex h-7 items-center rounded-s border border-border-card px-2.5 text-caption font-medium">{children}</span>;
}

/** A row of options in one box, such as Popular, Trending, Top rated. */
export function Segmented<T extends string>({ items, value, onChange, label }: {
  items: { id: T; label: string }[]; value: T; onChange: (v: T) => void; label: string;
}) {
  return (
    <div role="tablist" aria-label={label} className="inline-flex gap-1 rounded-m bg-surface p-1">
      {items.map((i) => (
        <button
          key={i.id}
          role="tab"
          aria-selected={i.id === value}
          onClick={() => onChange(i.id)}
          className={`h-9 rounded-s px-4 text-body font-medium transition duration-fast ease-snap active:scale-[0.97] ${
            i.id === value ? "bg-selected text-text" : "text-text-muted hover:opacity-85"
          }`}
        >
          {i.label}
        </button>
      ))}
    </div>
  );
}

export function Skeleton({ className = "" }: { className?: string }) {
  return <div className={`animate-pulse rounded-l bg-field ${className}`} />;
}

export function ErrorLine({ error, retry }: { error: CoreError; retry?: () => void }) {
  return (
    <p className="flex items-center gap-4 text-body-l text-danger" role="alert">
      {error.message}
      {retry && (
        <button onClick={retry} className="text-accent underline-offset-4 hover:underline">
          Retry
        </button>
      )}
    </p>
  );
}

export function Empty({ children }: { children: ReactNode }) {
  return <p className="text-body-l text-text-muted">{children}</p>;
}

export interface DropdownOption {
  value: string;
  label: string;
}

export interface DropdownGroup {
  label?: string;
  options: DropdownOption[];
}

interface DropdownProps {
  label: string;
  value: string | null;
  placeholder: string;
  options?: DropdownOption[];
  groups?: DropdownGroup[];
  icon?: IconName;
  align?: "left" | "right";
  onChange: (value: string | null) => void;
}

/** Styled dark dropdown menu replacing native OS `<select>` popups. */
export function Dropdown({
  label,
  value,
  placeholder,
  options,
  groups,
  icon,
  align = "left",
  onChange,
}: DropdownProps) {
  const [open, setOpen] = useState(false);
  const root = useRef<HTMLDivElement>(null);

  const sections: DropdownGroup[] = groups ?? [{ options: options ?? [] }];
  const selectedLabel =
    sections
      .flatMap((g) => g.options)
      .find((o) => o.value === value)?.label ?? null;

  useEffect(() => {
    if (!open) return;
    const onDown = (e: MouseEvent) => {
      if (root.current && !root.current.contains(e.target as Node)) setOpen(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setOpen(false);
    };
    window.addEventListener("mousedown", onDown);
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("mousedown", onDown);
      window.removeEventListener("keydown", onKey);
    };
  }, [open]);

  const active = value !== null && value !== "";

  return (
    <div ref={root} className="relative inline-block">
      <button
        type="button"
        aria-label={label}
        aria-haspopup="listbox"
        aria-expanded={open}
        onClick={() => setOpen((v) => !v)}
        className={`flex h-10 min-w-[136px] items-center justify-between gap-2.5 rounded-s border px-3.5 text-body transition duration-fast ease-snap active:scale-[0.98] focus-visible:outline-2 focus-visible:outline-accent ${
          active
            ? "border-accent/60 bg-selected font-semibold text-text"
            : open
              ? "border-border-card bg-selected text-text"
              : "border-border-card bg-surface text-text-soft hover:bg-field hover:text-text"
        }`}
      >
        <span className="flex min-w-0 items-center gap-2 truncate">
          {icon && <Icon name={icon} size={15} />}
          <span className="truncate">{selectedLabel ?? placeholder}</span>
        </span>
        <span className={`flex-none text-text-muted transition-transform duration-fast ease-snap ${open ? "rotate-180 text-text" : ""}`}>
          <Icon name="chevronDown" size={16} />
        </span>
      </button>

      {open && (
        <div
          role="listbox"
          aria-label={label}
          className={`screen-in absolute top-12 z-40 max-h-72 min-w-[200px] overflow-y-auto rounded-m border border-border-card bg-raised p-1.5 shadow-2xl ${
            align === "right" ? "right-0" : "left-0"
          }`}
        >
          <button
            type="button"
            role="option"
            aria-selected={!active}
            onClick={() => {
              onChange(null);
              setOpen(false);
            }}
            className={`flex h-9 w-full items-center justify-between gap-3 rounded-s px-3 text-left text-body transition duration-fast ease-snap ${
              !active ? "bg-selected font-semibold text-text" : "text-text-muted hover:bg-field hover:text-text"
            }`}
          >
            <span className="truncate">{placeholder}</span>
            {!active && (
              <span className="text-accent">
                <Icon name="check" size={15} />
              </span>
            )}
          </button>

          {sections.map((section, idx) => (
            <div key={section.label ?? idx} className={section.label ? "mt-1.5 border-t border-divider pt-1.5" : ""}>
              {section.label && (
                <div className="px-3 pb-1 pt-0.5 text-caption font-semibold text-text-muted">{section.label}</div>
              )}
              {section.options.map((opt) => {
                const isSelected = value === opt.value;
                return (
                  <button
                    key={opt.value}
                    type="button"
                    role="option"
                    aria-selected={isSelected}
                    onClick={() => {
                      onChange(opt.value);
                      setOpen(false);
                    }}
                    className={`flex h-9 w-full items-center justify-between gap-3 rounded-s px-3 text-left text-body transition duration-fast ease-snap ${
                      isSelected ? "bg-selected font-semibold text-text" : "text-text-soft hover:bg-field hover:text-text"
                    }`}
                  >
                    <span className="truncate">{opt.label}</span>
                    {isSelected && (
                      <span className="text-accent">
                        <Icon name="check" size={15} />
                      </span>
                    )}
                  </button>
                );
              })}
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
