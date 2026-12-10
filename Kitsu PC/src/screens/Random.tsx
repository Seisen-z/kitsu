import { useEffect } from "react";
import { api, toCoreError } from "../api";
import { Button, Empty, ErrorLine } from "../components/ui";
import { useAsync } from "../hooks";
import { useNav } from "../nav";

/** Picks a show and opens it. The details screen replaces this one. */
export function Random() {
  const nav = useNav();
  const pick = useAsync(() => api.randomAnime().catch((e) => { throw toCoreError(e); }), []);

  useEffect(() => {
    if (pick.data) nav.replace({ name: "details", id: pick.data.id });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [pick.data]);

  return (
    <div className="p-8">
      {pick.error ? (
        <div className="flex flex-col items-start gap-4">
          <ErrorLine error={pick.error} />
          <Button onClick={pick.retry}>Try again</Button>
        </div>
      ) : (
        <Empty>Picking a show</Empty>
      )}
    </div>
  );
}
