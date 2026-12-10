import { api } from "../api";
import { EpisodeCard, EpisodeGrid, EpisodeSkeletons } from "../components/EpisodeCard";
import { Empty, ErrorLine, PageHeader } from "../components/ui";
import { usePaged } from "../hooks";
import { clockTime } from "../lib";
import { useNav } from "../nav";

export function Latest() {
  const nav = useNav();
  const list = usePaged((p) => api.latestEpisodes(p), [], 24);

  return (
    <div className="p-8">
      <PageHeader title="Latest Episodes" subtitle="Episodes that aired in the last few days" />
      <div className="mt-6">
        {list.items.length === 0 && list.loading ? (
          <EpisodeSkeletons count={12} />
        ) : list.items.length === 0 && !list.error ? (
          <Empty>Nothing aired lately</Empty>
        ) : (
          <EpisodeGrid>
            {list.items.map(({ anime, airing }) => (
              <EpisodeCard
                key={`${anime.id}-${airing.episode}`}
                anime={anime}
                badge={clockTime(airing.airs_at)}
                label={`Episode ${airing.episode}`}
                title={anime.title}
                onOpen={() => nav.go({ name: "details", id: anime.id })}
              />
            ))}
          </EpisodeGrid>
        )}
        {list.error && <div className="mt-6"><ErrorLine error={list.error} retry={list.retry} /></div>}
        <div ref={list.sentinel} className="h-8" />
      </div>
    </div>
  );
}
