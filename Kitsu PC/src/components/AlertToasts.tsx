import { useEffect, useState } from "react";
import { onAlert, type InAppAlert } from "../alerts";
import { useNav } from "../nav";
import { Icon } from "./Icon";

/** Cards in the corner for new-episode alerts, shown while the app is open. Click one to open the show. */
export function AlertToasts() {
  const nav = useNav();
  const [list, setList] = useState<InAppAlert[]>([]);
  useEffect(() => onAlert((a) => {
    setList((l) => [...l.slice(-2), a]);
    window.setTimeout(() => setList((l) => l.filter((x) => x.id !== a.id)), 9000);
  }), []);
  if (list.length === 0) return null;
  return (
    <div className="pointer-events-none fixed bottom-6 right-6 z-[60] flex w-80 flex-col gap-2.5" role="status">
      {list.map((a) => (
        <div key={a.id} className="screen-in pointer-events-auto flex items-start gap-3 rounded-m border border-outline bg-field p-3.5 shadow-lg">
          <button
            className="min-w-0 flex-1 text-left"
            onClick={() => { setList((l) => l.filter((x) => x.id !== a.id)); if (a.animeId) nav.go({ name: "details", id: a.animeId, episode: a.episode }); }}
          >
            <div className="truncate text-body-l font-semibold">{a.title}</div>
            <div className="mt-0.5 text-caption text-text-muted">{a.body}</div>
          </button>
          <button aria-label="Dismiss" onClick={() => setList((l) => l.filter((x) => x.id !== a.id))} className="text-text-muted hover:opacity-85"><Icon name="close" size={16} /></button>
        </div>
      ))}
    </div>
  );
}
