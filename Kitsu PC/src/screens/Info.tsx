import { PageHeader } from "../components/ui";

type Page = "faq" | "terms" | "privacy";

const PAGES: Record<Page, { title: string; sections: { heading: string; body: string }[] }> = {
  faq: {
    title: "FAQ",
    sections: [
      { heading: "Where does the show data come from?", body: "Titles, covers, schedules and episode lists come from AniList." },
      { heading: "Where are my watchlist and progress kept?", body: "On this computer only, in a local database. Export them from Settings to move to another device." },
      { heading: "How do I play an episode?", body: "Open a show, pick an episode, and choose a quality and mirror." },
      { heading: "What are mirrors?", body: "Each quality can have several sources. If one is slow or fails, try the next mirror." },
    ],
  },
  terms: {
    title: "Terms of Service",
    sections: [
      { heading: "Use", body: "Kitsu is a personal tracking and playback tool. You are responsible for what you open with it." },
      { heading: "Content", body: "Kitsu does not host any video. Playback uses links you provide." },
      { heading: "No warranty", body: "The app is provided as is, without any guarantee." },
    ],
  },
  privacy: {
    title: "Privacy Policy",
    sections: [
      { heading: "Your data", body: "Your watchlist, progress and settings stay on this device." },
      { heading: "Network requests", body: "Kitsu asks AniList for show data. Playback connects to the sources for the episode you chose." },
      { heading: "No accounts", body: "There is no sign in, no analytics and no tracking." },
    ],
  },
};

export function Info({ page }: { page: Page }) {
  const { title, sections } = PAGES[page];
  return (
    <div className="p-8">
      <PageHeader title={title} />
      <div className="mt-8 flex max-w-2xl flex-col gap-7">
        {sections.map((s) => (
          <section key={s.heading}>
            <h2 className="font-display text-section font-semibold">{s.heading}</h2>
            <p className="mt-1.5 text-body-l text-text-soft">{s.body}</p>
          </section>
        ))}
      </div>
    </div>
  );
}
