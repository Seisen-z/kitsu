import { Cover } from "../components/Cover";
import { openUrl } from "@tauri-apps/plugin-opener";
import { Fragment, useMemo, useState, type ReactNode } from "react";
import { api, toCoreError } from "../api";
import { EpisodeCard, EpisodeGrid } from "../components/EpisodeCard";
import { PosterCard, PosterGrid } from "../components/PosterCard";
import { savedMirror } from "../mirror";
import { Sheet } from "../components/Sheet";
import { Tabs } from "../components/Tabs";
import { Icon } from "../components/Icon";
import { ReleaseRow } from "../components/ReleaseRow";
import { Button, Chip, Empty, Segmented, ErrorLine, Grain, Skeleton } from "../components/ui";
import { byCodec, CodecSelect, useCodec } from "../codec";
import { useAsync } from "../hooks";
import { mirrors, airingLabel, countdown, episodeName, isCinema, dateLabel, formatLabel, fraction, heroGradient, posterGradient, titleCase } from "../lib";
import { useNav } from "../nav";
import { STATUSES, type AnimeDetails, type CoreError, type Progress, type WatchStatus } from "../types";

/** The first episode that has aired and is not finished. Falls back to episode 1. */
function nextToWatch(d: AnimeDetails, progress: Progress[]): number {
  const done = new Set(progress.filter((p) => p.finished).map((p) => p.episode));
  return d.episode_list.find((e) => e.aired && !done.has(e.number))?.number ?? d.episode_list[0]?.number ?? 1;
}

function ListMenu({ details }: { details: AnimeDetails }) {
  const [open, setOpen] = useState(false);
  const entry = useAsync(() => api.watchEntry(details.summary.id), [details.summary.id]);
  const [error, setError] = useState<CoreError | null>(null);

  const change = async (run: () => Promise<void>) => {
    try {
      await run();
      setError(null);
      setOpen(false);
      entry.retry();
    } catch (e) {
      setError(toCoreError(e));
    }
  };

  const current = entry.data?.status;
  return (
    <div className="relative">
      <Button variant="secondary" onClick={() => setOpen((o) => !o)} aria-expanded={open}>
        {current ?? "Add to list"}
      </Button>
      {open && (
        <div className="absolute right-0 top-14 z-10 w-48 rounded-m border border-border-card bg-raised p-1.5">
          {STATUSES.map((s: WatchStatus) => (
            <button
              key={s}
              onClick={() => change(() => api.setStatus(details.summary, s))}
              className={`flex h-10 w-full items-center rounded-s px-3 text-body hover:bg-selected ${s === current ? "font-semibold text-accent" : ""}`}
            >
              {s}
            </button>
          ))}
          {current && (
            <button
              onClick={() => change(() => api.removeFromList(details.summary.id))}
              className="flex h-10 w-full items-center rounded-s px-3 text-body text-text-muted hover:bg-selected"
            >
              Remove
            </button>
          )}
          {error && <p className="px-3 py-2 text-caption text-danger">{error.message}</p>}
        </div>
      )}
    </div>
  );
}

function Releases({ details, episode }: { details: AnimeDetails; episode: number }) {
  const nav = useNav();
  const releases = useAsync(() => api.releases(details.summary, episode), [details.summary.id, episode]);
  const [codec, setCodec] = useCodec();
  const shown = byCodec(releases.data ?? [], codec);

  const play = (input: string) => nav.go({ name: "player", anime: details.summary, episode, input: input.trim() });

  return (
    <section>
      <div className="mb-3 flex items-center justify-between gap-3">
        <span className="text-caption text-text-muted">From the Kitsu provider</span>
        <CodecSelect list={releases.data ?? []} codec={codec} onChange={setCodec} />
      </div>
      <div className="flex flex-col gap-2.5">
        {releases.error ? (
          <ErrorLine error={releases.error} retry={releases.retry} />
        ) : releases.loading && !releases.data ? (
          <Skeleton className="h-16" />
        ) : releases.data && shown.length === 0 ? (
          <Empty>{releases.data.length > 0 ? `No ${codec} releases. Try the other format` : "No releases found"}</Empty>
        ) : (
          mirrors(shown).map(({ release, mirror }, i) => (
            <ReleaseRow key={release.magnet} quality={release.quality} mirror={mirror} size={release.size_bytes} subtitles={release.subtitles} selected={i === 0} onPick={() => play(release.magnet)} />
          ))
        )}
      </div>


    </section>
  );
}

function InfoRow({ label, value }: { label: string; value: ReactNode }) {
  if (!value) return null;
  return (
    <div className="flex justify-between gap-4 border-b border-divider py-2.5 text-body">
      <span className="text-text-muted">{label}</span>
      <span className="min-w-0 text-right font-medium">{value}</span>
    </div>
  );
}

/** A row of names. Each opens everything that person or company worked on. */
function CreditRow({ label, id, names = [] }: { label: string; id: number; names?: string[] }) {
  const nav = useNav();
  if (names.length === 0) return null;
  return (
    <InfoRow
      label={label}
      value={names.slice(0, 6).map((n, i) => (
        <Fragment key={n}>
          {i > 0 && ", "}
          <button onClick={() => nav.go({ name: "credit", id, person: n })} className="text-right hover:text-accent hover:underline">
            {n}
          </button>
        </Fragment>
      ))}
    />
  );
}

type Tab = "Episodes" | "Relations" | "Recommendations";

export function Details({ id, episode }: { id: number; episode?: number }) {
  const nav = useNav();
  const details = useAsync(() => api.details(id), [id]);
  const progress = useAsync(() => api.episodeProgress(id), [id]);
  // Every season of the show, found by following its prequels and sequels.
  const showSeasons = useAsync(() => api.seasons(id), [id]);
  const [picked, setPicked] = useState<number | null>(episode ?? null);
  const [sheet, setSheet] = useState(episode !== undefined);
  const [tab, setTab] = useState<Tab>("Episodes");
  const [more, setMore] = useState(false);

  const d = details.data;
  const selected = useMemo(() => picked ?? (d ? nextToWatch(d, progress.data ?? []) : 1), [picked, d, progress.data]);
  const byEpisode = useMemo(() => new Map((progress.data ?? []).map((p) => [p.episode, p])), [progress.data]);

  // TV series from the movie catalog are grouped by season.
  const seasons = useMemo(
    () => (d && isCinema(d.summary) && d.summary.format !== "MOVIE" ? [...new Set(d.episode_list.map((e) => Math.floor(e.number / 1000)))] : []),
    [d],
  );
  const [season, setSeason] = useState<number | null>(null);
  const shownSeason = season ?? (seasons.includes(Math.floor(selected / 1000)) ? Math.floor(selected / 1000) : seasons[0]);

  if (details.error && !d) {
    return (
      <div className="p-8">
        <button onClick={nav.back} aria-label="Back" className="mb-4 flex h-11 w-11 items-center"><Icon name="back" size={26} /></button>
        <ErrorLine error={details.error} retry={details.retry} />
      </div>
    );
  }

  const s = d?.summary;
  const choose = (n: number) => {
    // An episode watched before opens straight on the mirror used then.
    const saved = s ? savedMirror(s.id, n) : "";
    if (s && saved) return nav.go({ name: "player", anime: s, episode: n, input: saved });
    setPicked(n);
    setSheet(true);
  };
  const tabs: Tab[] = d
    ? (["Episodes", d.relations.length ? "Relations" : null, d.recommendations.length ? "Recommendations" : null].filter(Boolean) as Tab[])
    : ["Episodes"];
  const synopsis = s?.synopsis ?? "";
  const long = synopsis.length > 320;

  return (
    <div className="relative min-h-full">
      <div className="absolute inset-x-0 top-0 h-[280px]" style={s?.banner_url ? undefined : { background: heroGradient(s?.cover_color ?? null) }}>
        {s?.banner_url && <img src={s.banner_url} alt="" className="h-full w-full object-cover" />}
        <Grain />
        <div className="absolute inset-0 bg-gradient-to-t from-bg to-bg/40" />
      </div>

      <div className="relative px-8 pb-10 pt-5">
        <button
          onClick={nav.back}
          aria-label="Back"
          className="flex h-11 w-11 items-center justify-center transition duration-fast ease-snap hover:opacity-85 active:scale-[0.97]"
        >
          <Icon name="back" size={26} />
        </button>

        <div className="mt-24 flex gap-10">
          <aside className="w-[260px] flex-none">
            <div className="relative aspect-[2/3] overflow-hidden rounded-l" style={{ background: s ? posterGradient(s) : undefined }}>
              <Cover src={s?.cover_url} title={s?.title ?? ""} className="absolute inset-0 h-full w-full object-cover" />
              <Grain />
            </div>
            {d?.trailer_url && (
              <Button variant="secondary" icon="play" className="mt-4 w-full justify-center" onClick={() => openUrl(d.trailer_url!)}>
                Watch Trailer
              </Button>
            )}
            {d?.next_airing && (
              <div className="mt-4 rounded-m border border-border-card p-4">
                <div className="text-caption text-text-muted">{episodeName(d.summary, d.next_airing.episode)} airs in</div>
                <div className="mt-1 font-display text-section font-semibold">{countdown(d.next_airing.airs_at)}</div>
                <div className="mt-0.5 text-caption text-text-muted">{airingLabel(d.next_airing.airs_at)}</div>
              </div>
            )}
            {d && (
              <div className="mt-4">
                <InfoRow label="Type" value={formatLabel(s!.format)} />
                <InfoRow label="Status" value={s!.status ? titleCase(s!.status) : null} />
                <InfoRow label="Episodes" value={s!.episodes ? String(s!.episodes) : null} />
                <InfoRow label="Season" value={s!.season ? `${titleCase(s!.season)} ${s!.year ?? ""}`.trim() : null} />
                <InfoRow label="Premiered" value={dateLabel(d.start_date)} />
                <CreditRow label="Studio" id={id} names={d.studios} />
                <CreditRow label="Producers" id={id} names={d.producers} />
                <CreditRow label="Network" id={id} names={d.networks} />
                <CreditRow label="Cast" id={id} names={d.cast} />
                <CreditRow label="Director" id={id} names={d.directors} />
                <CreditRow label="Writers" id={id} names={d.writers} />
                <InfoRow label="Runtime" value={isCinema(s!) && d.episode_list[0]?.duration_min ? `${d.episode_list[0].duration_min} min` : null} />
                <InfoRow label="Country" value={d.country} />
                <InfoRow label="Awards" value={d.awards} />
              </div>
            )}
          </aside>

          <div className="min-w-0 flex-1">
            {!s ? (
              <Skeleton className="h-40" />
            ) : (
              <>
                <h1 className="font-display text-display-m font-bold">{s.title}</h1>
                {s.title_romaji && s.title_romaji !== s.title && <div className="mt-1.5 text-body-l text-text-muted">{s.title_romaji}</div>}
                <div className="mt-4 flex flex-wrap items-center gap-2">
                  {s.genres.map((g) => <Chip key={g}>{g}</Chip>)}
                  {s.score !== null && (
                    <span className="ml-1 flex items-center gap-1 text-body-l font-semibold">
                      <Icon name="star" size={16} /> {(s.score / 10).toFixed(1)}
                    </span>
                  )}
                </div>
                <div className="mt-5 flex gap-2.5">
                  <Button icon="play" onClick={() => choose(selected)}>{s.format === "MOVIE" && isCinema(s) ? "Watch movie" : `Watch ${episodeName(s, selected).toLowerCase()}`}</Button>
                  {d && <ListMenu details={d} />}
                </div>
                {synopsis && (
                  <div className="mt-6 max-w-3xl">
                    <p className={`text-body-l text-text-synopsis ${more ? "" : "line-clamp-4"}`}>{synopsis}</p>
                    {long && (
                      <button onClick={() => setMore((m) => !m)} className="mt-1.5 text-body font-medium text-accent hover:underline">
                        {more ? "Show less" : "Read more"}
                      </button>
                    )}
                  </div>
                )}
              </>
            )}

            <div className="mt-8 border-b border-divider">
              <Tabs items={tabs} value={tab} onChange={setTab} />
            </div>

            <div className="mt-6">
              {!d ? (
                <Skeleton className="h-60" />
              ) : tab === "Episodes" ? (
                d.episode_list.length === 0 ? (
                  <Empty>No episodes listed yet</Empty>
                ) : (
                  <>
                  {(showSeasons.data?.length ?? 0) > 1 && (
                    <div className="mb-5 flex flex-wrap items-center gap-3">
                      <Segmented
                        label="Seasons of this show"
                        items={(showSeasons.data ?? []).map((a, i) => ({ id: String(a.id), label: `Season ${i + 1}` }))}
                        value={String(id)}
                        onChange={(v) => nav.replace({ name: "details", id: Number(v) })}
                      />
                    </div>
                  )}
                  {seasons.length > 1 && (
                    <div className="mb-5">
                      <Segmented
                        label="Season"
                        items={seasons.map((n) => ({ id: String(n), label: `Season ${n}` }))}
                        value={String(shownSeason)}
                        onChange={(v) => setSeason(Number(v))}
                      />
                    </div>
                  )}
                  <EpisodeGrid min={200}>
                    {d.episode_list.filter((e) => seasons.length === 0 || Math.floor(e.number / 1000) === shownSeason).map((e) => {
                      const p = byEpisode.get(e.number);
                      const upcoming = d.next_airing?.episode === e.number ? d.next_airing.airs_at : undefined;
                      return (
                        <div key={e.number} className={e.aired ? "" : "pointer-events-none opacity-50"}>
                          <EpisodeCard
                            anime={d.summary}
                            image={e.thumb_url}
                            badge={e.duration_min ? `${e.duration_min} min` : undefined}
                            label={e.aired ? episodeName(d.summary, e.number) : `${episodeName(d.summary, e.number)} · ${upcoming ? airingLabel(upcoming) : "Not aired"}`}
                            title={e.title ?? episodeName(d.summary, e.number)}
                            progress={e.aired && p ? fraction(p) : undefined}
                            current={e.number === selected}
                            onOpen={() => choose(e.number)}
                          />
                        </div>
                      );
                    })}
                  </EpisodeGrid>
                  </>
                )
              ) : tab === "Relations" ? (
                <PosterGrid dense>
                  {d.relations.map((r) => (
                    <PosterCard key={r.anime.id} anime={r.anime} fullTitle badge={titleCase(r.relation)} onOpen={() => nav.go({ name: "details", id: r.anime.id })} />
                  ))}
                </PosterGrid>
              ) : (
                <PosterGrid dense>
                  {d.recommendations.map((a) => (
                    <PosterCard key={a.id} anime={a} onOpen={() => nav.go({ name: "details", id: a.id })} />
                  ))}
                </PosterGrid>
              )}
            </div>
          </div>
        </div>
      </div>

      {sheet && d && (
        <Sheet title={episodeName(d.summary, selected)} onClose={() => setSheet(false)}>
          <Releases details={d} episode={selected} />
        </Sheet>
      )}
    </div>
  );
}
