// Line icons on a 24 grid, 2 stroke, round caps. Paths come from the design prototype.

const PATHS = {
  home: <><path d="M3 11l9-8 9 8" /><path d="M5 10v10h14V10" /></>,
  search: <><circle cx="11" cy="11" r="7" /><path d="M20 20l-4-4" /></>,
  bookmark: <path d="M6 3h12v18l-6-4-6 4z" />,
  settings: <><path d="M4 7h10M18 7h2M4 17h2M10 17h10" /><circle cx="16" cy="7" r="2" /><circle cx="8" cy="17" r="2" /></>,
  browse: <><path d="M5 4v16" /><path d="M10 4v16" /><path d="M14.5 5.5l4.5 14" /></>,
  calendar: <><rect x="4" y="5" width="16" height="15" rx="2" /><path d="M4 10h16M9 3v4M15 3v4" /></>,
  tv: <><rect x="3" y="5" width="18" height="12" rx="2" /><path d="M8 21h8M12 17v4" /></>,
  film: <><rect x="4" y="4" width="16" height="16" rx="2" /><path d="M8 4v16M16 4v16M4 9h4M4 15h4M16 9h4M16 15h4" /></>,
  compass: <><circle cx="12" cy="12" r="9" /><path d="M15.5 8.5l-2 5-5 2 2-5z" /></>,
  shuffle: <><path d="M4 7h3c3.5 0 5 10 9 10h4" /><path d="M17 14l3 3-3 3" /><path d="M4 17h3c1.5 0 2.7-1.7 3.7-3.4" /><path d="M13.3 9.4C14.2 8 15 7 16.5 7H20" /><path d="M17 4l3 3-3 3" /></>,
  lock: <><rect x="5" y="11" width="14" height="9" rx="2" /><path d="M8 11V8a4 4 0 018 0v3" /></>,
  unlock: <><rect x="5" y="11" width="14" height="9" rx="2" /><path d="M8 11V8a4 4 0 017.5-2" /></>,
  clock: <><circle cx="12" cy="12" r="9" /><path d="M12 7v5l3 2" /></>,
  help: <><circle cx="12" cy="12" r="9" /><path d="M9.5 9.5a2.5 2.5 0 015 0c0 1.5-2.5 2-2.5 3.5M12 17h.01" /></>,
  scale: <><path d="M12 4v16M7 20h10M5 7h14" /><path d="M5 7l-3 7a3 3 0 006 0zM19 7l-3 7a3 3 0 006 0z" /></>,
  file: <><path d="M7 3h7l5 5v13H7z" /><path d="M14 3v5h5M10 13h6M10 17h6" /></>,
  filter: <path d="M4 6h16M7 12h10M10 18h4" />,
  sort: <><path d="M8 4v16M4 16l4 4 4-4" /><path d="M16 20V4M12 8l4-4 4 4" /></>,
  info: <><circle cx="12" cy="12" r="9" /><path d="M12 11v6M12 7.5h.01" /></>,
  plus: <path d="M12 5v14M5 12h14" />,
  chevronRight: <path d="M9 5l7 7-7 7" />,
  chevronDown: <path d="M6 9l6 6 6-6" />,
  close: <path d="M6 6l12 12M18 6L6 18" />,
  back: <path d="M15 5l-7 7 7 7" />,
  fullscreen: <path d="M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5" />,
  volume: <><path d="M4 9.5h3.5L12 5.5v13l-4.5-4H4z" /><path d="M16 9a4 4 0 010 6M18.5 6.5a8 8 0 010 11" /></>,
  volumeMute: <><path d="M4 9.5h3.5L12 5.5v13l-4.5-4H4z" /><path d="M16 9.5l5 5M21 9.5l-5 5" /></>,
  replay: <><path d="M4.5 12a7.5 7.5 0 107.5-7.5H8" /><path d="M10.5 2l-3 2.5 3 2.5" /></>,
  forward: <><path d="M19.5 12A7.5 7.5 0 1112 4.5h4" /><path d="M13.5 2l3 2.5-3 2.5" /></>,
  subtitles: <><rect x="3" y="5" width="18" height="14" rx="3" /><path d="M7 11h3M13 11h4M7 15h5M15 15h2" /></>,
  audio: <path d="M4 10v4M8 7v10M12 4v16M16 7v10M20 10v4" />,
  cog: <><circle cx="12" cy="12" r="3" /><path d="M12 2.5v3M12 18.5v3M2.5 12h3M18.5 12h3M5.3 5.3l2.1 2.1M16.6 16.6l2.1 2.1M18.7 5.3l-2.1 2.1M7.4 16.6l-2.1 2.1" /></>,
  more: <><circle cx="5" cy="12" r="1.3" /><circle cx="12" cy="12" r="1.3" /><circle cx="19" cy="12" r="1.3" /></>,
  episodes: <><path d="M3 6h11M3 12h7M3 18h7" /><path d="M14 11l7 4.5-7 4.5z" /></>,
  camera: <><path d="M4 8h3l1.5-2.5h7L17 8h3v11H4z" /><circle cx="12" cy="13" r="3.5" /></>,
  keyboard: <><rect x="3" y="6" width="18" height="12" rx="2" /><path d="M7 10h.01M11 10h.01M15 10h.01M7 14h10" /></>,
  pip: <><rect x="3" y="5" width="18" height="14" rx="2" /><rect x="12" y="12" width="6" height="4" rx="1" /></>,
  stats: <path d="M3 12h4l3-7 4 14 3-7h4" />,
  download: <><path d="M12 4v11M7 11l5 5 5-5" /><path d="M5 20h14" /></>,
  trash: <><path d="M4 7h16M10 11v6M14 11v6" /><path d="M6 7l1 13h10l1-13M9 7V4h6v3" /></>,
  check: <path d="M5 12.5l4.5 4.5L19 7.5" />,
} as const;

const FILLED = {
  play: <path d="M6 3l15 9-15 9z" />,
  pause: <><rect x="5" y="4" width="5" height="16" rx="1" /><rect x="14" y="4" width="5" height="16" rx="1" /></>,
  skipBack: <><path d="M11 5l-8 7 8 7z" /><path d="M21 5l-8 7 8 7z" /></>,
  skipForward: <><path d="M13 5l8 7-8 7z" /><path d="M3 5l8 7-8 7z" /></>,
  next: <><path d="M5 5l10 7-10 7z" /><rect x="17" y="5" width="3" height="14" /></>,
  skipPrev: <><path d="M19 5l-10 7 10 7z" /><rect x="4" y="5" width="3" height="14" /></>,
  star: <path d="M12 3l2.8 5.8 6.2.9-4.5 4.4 1.1 6.2L12 17.3l-5.6 3 1.1-6.2L3 9.7l6.2-.9z" />,
} as const;

export type IconName = keyof typeof PATHS | keyof typeof FILLED;

export function Icon({ name, size = 24, label }: { name: IconName; size?: number; label?: string }) {
  const filled = name in FILLED;
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill={filled ? "currentColor" : "none"}
      stroke={filled ? undefined : "currentColor"}
      strokeWidth={2}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden={label ? undefined : true}
      aria-label={label}
    >
      {filled ? FILLED[name as keyof typeof FILLED] : PATHS[name as keyof typeof PATHS]}
    </svg>
  );
}
