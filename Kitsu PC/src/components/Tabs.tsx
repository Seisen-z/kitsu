export function Tabs<T extends string>({ items, value, onChange }: { items: T[]; value: T; onChange: (v: T) => void }) {
  return (
    <div role="tablist" className="flex gap-7">
      {items.map((item) => {
        const on = item === value;
        return (
          <button
            key={item}
            role="tab"
            aria-selected={on}
            onClick={() => onChange(item)}
            className={`border-b-2 py-2.5 text-body-l transition duration-fast ease-snap ${
              on ? "border-accent font-semibold text-accent" : "border-transparent text-text-muted hover:opacity-85"
            }`}
          >
            {item}
          </button>
        );
      })}
    </div>
  );
}
