import { open } from "@tauri-apps/plugin-dialog";
import { useEffect, useState } from "react";
import { api, toCoreError } from "../api";
import { Button } from "./ui";

/** Where new downloads are saved, with buttons to pick another folder or go back to the built-in one. */
export function DownloadFolder({ className = "" }: { className?: string }) {
  const [path, setPath] = useState("");
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    void api.downloadFolder().then(setPath).catch(() => {});
  }, []);

  const apply = async (next: string) => {
    setError(null);
    try {
      setPath(await api.setDownloadFolder(next));
    } catch (e) {
      setError(toCoreError(e).message);
    }
  };

  const choose = async () => {
    const picked = await open({ directory: true, multiple: false, defaultPath: path || undefined, title: "Choose where downloads are saved" });
    if (typeof picked === "string") await apply(picked);
  };

  return (
    <div className={className}>
      <div className="flex items-center gap-3">
        <div className="min-w-0 flex-1">
          <div className="text-caption text-text-muted">Saved to</div>
          <div className="truncate text-body font-semibold" title={path}>{path || "Loading..."}</div>
        </div>
        <Button variant="secondary" onClick={() => void choose()}>Change</Button>
        <Button variant="secondary" onClick={() => void apply("")}>Reset</Button>
      </div>
      {error && <p className="mt-2 text-body text-danger">{error}</p>}
      <p className="mt-1 text-caption text-text-muted">Applies to new downloads. Videos already saved stay where they are and keep playing.</p>
    </div>
  );
}
