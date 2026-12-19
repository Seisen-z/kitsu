import { useState } from "react";
import legal from "../legal.json";

type Page = "faq" | "terms" | "privacy";

interface Card { title: string; bullets?: string[]; body?: string }
interface Section { heading: string; badge?: string; paragraphs?: string[]; highlights?: { title: string; body: string }[]; cards?: Card[]; footnote?: string }
interface LegalPage { title: string; tag: string; subtitle: string; updated: string; note: { title: string; body: string }; sections: Section[] }
interface Faq { title: string; subtitle: string; guidelines: { title: string; items: string[] }; groups: { name: string; items: { q: string; a: string }[] }[] }

const box = "rounded-m border border-outline bg-surface/40";

function Chevron({ open }: { open: boolean }) {
  return (
    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" className={`shrink-0 text-text-muted transition-transform duration-fast ease-snap ${open ? "rotate-180" : ""}`} aria-hidden>
      <path d="M6 9l6 6 6-6" />
    </svg>
  );
}

function FaqPage({ faq }: { faq: Faq }) {
  const [open, setOpen] = useState<string | null>(null);
  return (
    <div className="mx-auto max-w-3xl px-8 py-12">
      <h1 className="font-display text-title-l font-bold">{faq.title}</h1>
      <p className="mt-2 text-body-l text-text-muted">{faq.subtitle}</p>

      <div className={`mt-8 p-5 ${box}`}>
        <div className="text-body font-semibold">{faq.guidelines.title}</div>
        <ol className="mt-3 flex flex-col gap-2 text-body text-text-muted">
          {faq.guidelines.items.map((t, i) => <li key={t}>{i + 1}. {t}</li>)}
        </ol>
      </div>

      {faq.groups.map((g) => (
        <section key={g.name} className="mt-10">
          <h2 className="text-caption font-semibold uppercase tracking-wide text-text-muted">{g.name}</h2>
          <div className="mt-3">
            {g.items.map((it, i) => {
              const key = `${g.name}:${it.q}`;
              const isOpen = open === key;
              return (
                <div key={key} className={i > 0 ? "border-t border-outline" : ""}>
                  <button onClick={() => setOpen(isOpen ? null : key)} aria-expanded={isOpen} className="flex w-full items-center justify-between gap-4 py-4 text-left text-body-l font-semibold transition duration-fast ease-snap hover:opacity-85">
                    <span>{it.q}</span>
                    <Chevron open={isOpen} />
                  </button>
                  {isOpen && <p className="pb-4 text-body-l leading-relaxed text-text-soft">{it.a}</p>}
                </div>
              );
            })}
          </div>
        </section>
      ))}
    </div>
  );
}

function CardView({ c }: { c: Card }) {
  return (
    <div className={`p-5 ${box}`}>
      <div className="text-body font-semibold">{c.title}</div>
      {c.body && <p className="mt-2 text-body text-text-muted">{c.body}</p>}
      {c.bullets && (
        <ul className="mt-3 flex flex-col gap-2 text-body text-text-muted">
          {c.bullets.map((b) => (
            <li key={b} className="flex gap-2.5"><span className="mt-2 h-1 w-1 shrink-0 rounded-full bg-text-muted" />{b}</li>
          ))}
        </ul>
      )}
    </div>
  );
}

function LegalPageView({ page }: { page: LegalPage }) {
  const jump = (i: number) => document.getElementById(`section-${i + 1}`)?.scrollIntoView({ behavior: "smooth", block: "start" });
  return (
    <div className="mx-auto max-w-2xl px-8 py-12">
      <span className="rounded-s border border-outline px-2 py-1 text-caption font-semibold tracking-wide text-text-soft">{page.tag}</span>
      <h1 className="mt-4 font-display text-title-l font-bold">{page.title}</h1>
      <p className="mt-3 text-body-l text-text-muted">{page.subtitle}</p>
      <p className="mt-4 text-caption text-text-muted">{page.updated}</p>

      <div className="mt-8 flex gap-3 rounded-m border border-outline bg-field/40 p-4">
        <div>
          <div className="text-body font-semibold">{page.note.title}</div>
          <p className="mt-1 text-caption text-text-muted">{page.note.body}</p>
        </div>
      </div>

      <nav aria-label="On this page" className={`mt-5 p-5 ${box}`}>
        <div className="text-caption font-semibold uppercase tracking-wide text-text-muted">On this page</div>
        <div className="mt-3 grid grid-cols-2 gap-x-6 gap-y-1.5">
          {page.sections.map((s, i) => (
            <button key={s.heading} onClick={() => jump(i)} className="text-left text-body text-text-muted transition duration-fast ease-snap hover:text-text">{s.heading}</button>
          ))}
        </div>
      </nav>

      {page.sections.map((s, i) => (
        <section key={s.heading} id={`section-${i + 1}`} className="mt-12 scroll-mt-8">
          <h2 className="flex items-center gap-3 font-display text-section font-semibold">
            {i + 1}. {s.heading}
            {s.badge && <span className="rounded-s bg-field px-2 py-0.5 text-caption font-semibold uppercase tracking-wide text-text-soft">{s.badge}</span>}
          </h2>
          {s.paragraphs?.map((p) => <p key={p} className="mt-3 text-body-l leading-relaxed text-text-soft">{p}</p>)}
          {s.highlights && (
            <div className="mt-4 grid grid-cols-2 gap-3">
              {s.highlights.map((h) => (
                <div key={h.title} className="rounded-m border border-accent/30 bg-accent/5 p-4">
                  <div className="text-body font-semibold">{h.title}</div>
                  <p className="mt-1.5 text-caption leading-relaxed text-text-muted">{h.body}</p>
                </div>
              ))}
            </div>
          )}
          {s.cards && <div className="mt-4 flex flex-col gap-3">{s.cards.map((c) => <CardView key={c.title} c={c} />)}</div>}
          {s.footnote && <p className="mt-4 text-body font-semibold text-text-soft">{s.footnote}</p>}
        </section>
      ))}
    </div>
  );
}

export function Info({ page }: { page: Page }) {
  if (page === "faq") return <FaqPage faq={legal.faq as Faq} />;
  return <LegalPageView page={legal[page] as LegalPage} />;
}
