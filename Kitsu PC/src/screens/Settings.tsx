import { disable, enable, isEnabled } from "@tauri-apps/plugin-autostart";
import { open, save } from "@tauri-apps/plugin-dialog";
import { useEffect, useState, type ReactNode } from "react";
import { ALERTS_BLOCKED, allowAlerts, testAlert } from "../alerts";
import { api, toCoreError } from "../api";
import { CODEC_LABEL, CODECS, useCodec, type Codec } from "../codec";
import { Button, ErrorLine, Segmented } from "../components/ui";
import { sizeLabel } from "../lib";
import type { CoreError } from "../types";
import { UpdateButton, updateLabel, useAppVersion, useUpdateState } from "../updates";
import { usePlayerPrefs, type Fit, type SubSize, type SubStyle } from "./playerPrefs";

const LANGUAGES = [
  ["en", "English"], ["ja", "Japanese"], ["es", "Spanish"], ["pt", "Portuguese"], ["fr", "French"],
  ["de", "German"], ["it", "Italian"], ["ar", "Arabic"], ["ru", "Russian"], ["ko", "Korean"], ["zh", "Chinese"],
];

function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="mt-8">
      <h2 className="mb-3 font-display text-section font-semibold">{title}</h2>
      <div className="divide-y divide-divider overflow-hidden rounded-l border border-border-card bg-surface">{children}</div>
    </section>
  );
}

function Row({ title, hint, children }: { title: string; hint?: string; children: ReactNode }) {
  return (
    <div className="flex min-h-[68px] items-center justify-between gap-6 px-5 py-3">
      <div className="min-w-0">
        <div className="text-body-l font-semibold">{title}</div>
        {hint && <div className="mt-0.5 text-body text-text-muted">{hint}</div>}
      </div>
      <div className="flex-none">{children}</div>
    </div>
  );
}

function Toggle({ on, onChange, label }: { on: boolean; onChange: (v: boolean) => void; label: string }) {
  return (
    <button
      role="switch"
      aria-checked={on}
      aria-label={label}
      onClick={() => onChange(!on)}
      className={`flex h-7 w-12 items-center rounded-bar px-1 transition duration-fast ease-snap ${on ? "bg-accent" : "bg-track"}`}
    >
      <span className={`h-5 w-5 rounded-bar bg-text transition duration-fast ease-snap ${on ? "translate-x-5" : ""}`} />
    </button>
  );
}

export function Settings() {
  const updateState = useUpdateState();
  const version = useAppVersion();
  const [prefs, setPrefs] = usePlayerPrefs();
  const [codec, setCodec] = useCodec();
  const [language, setLanguage] = useState("en");
  const [autoClear, setAutoClear] = useState(false);
  const [alerts, setAlerts] = useState(false);
  const [startup, setStartup] = useState(false);
  const [startMinimized, setStartMinimized] = useState(false);
  const [closeToTray, setCloseToTray] = useState(false);
  const [autoUpdate, setAutoUpdate] = useState(true);
  const [discord, setDiscord] = useState(true);
  const [used, setUsed] = useState<number | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [error, setError] = useState<CoreError | null>(null);

  useEffect(() => {
    api.getSetting("subtitle_language").then((v) => v && setLanguage(v), () => {});
    api.getSetting("discord_presence").then((v) => setDiscord(v !== "off"), () => {});
    api.getSetting("notify_episodes").then((v) => setAlerts(v === "on"), () => {});
    api.getSetting("auto_clear").then((v) => setAutoClear(v === "on"), () => {});
    isEnabled().then(setStartup, () => {});
    api.getSetting("start_minimized").then((v) => setStartMinimized(v === "on"), () => {});
    api.getSetting("close_to_tray").then((v) => setCloseToTray(v === "on"), () => {});
    api.getSetting("auto_update").then((v) => setAutoUpdate(v !== "off"), () => {});
    api.storageBytes().then(setUsed, () => setUsed(null));
  }, []);

  const run = async (job: () => Promise<string | null>) => {
    setError(null);
    setMessage(null);
    try {
      setMessage(await job());
    } catch (e) {
      setError(toCoreError(e));
    }
  };

  const clear = () =>
    run(async () => {
      setUsed(await api.clearStorage());
      return "Saved videos removed";
    });

  const exportFile = () =>
    run(async () => {
      const path = await save({ defaultPath: "kitsu-history.json", filters: [{ name: "Kitsu history", extensions: ["json"] }] });
      if (!path) return null;
      await api.exportHistory(path);
      return "History exported";
    });

  const importFile = () =>
    run(async () => {
      const path = await open({ multiple: false, filters: [{ name: "Kitsu history", extensions: ["json"] }] });
      if (typeof path !== "string") return null;
      const r = await api.importHistory(path);
      return `Imported ${r.watchlist} list entries and ${r.progress} episodes`;
    });

  const select = "h-10 rounded-s bg-field px-3 text-body text-text outline-none focus-visible:outline-2 focus-visible:outline-accent";

  return (
    <div className="mx-auto max-w-3xl p-8 pb-16">
      <h1 className="font-display text-title-l font-bold">Settings</h1>
      <p className="mt-1 text-body-l text-text-muted">Changes save as you make them.</p>

      <Section title="General">
        <Row title="Launch Kitsu when Windows starts" hint="Opens Kitsu for you when you sign in to Windows.">
          <Toggle
            label="Launch Kitsu when Windows starts"
            on={startup}
            onChange={(v) =>
              void run(async () => {
                await (v ? enable() : disable());
                setStartup(v);
                return null;
              })
            }
          />
        </Row>
        <Row title="Start in the system tray" hint="When Kitsu starts with Windows, keep it hidden in the tray until you open it.">
          <Toggle
            label="Start in the system tray"
            on={startMinimized}
            onChange={(v) =>
              void run(async () => {
                await api.setSetting("start_minimized", v ? "on" : "off");
                setStartMinimized(v);
                return null;
              })
            }
          />
        </Row>
        <Row title="Close to the system tray instead of exiting" hint="Hides Kitsu in the tray when you click X. Use the tray icon to open it again or quit.">
          <Toggle
            label="Close to the system tray"
            on={closeToTray}
            onChange={(v) =>
              void run(async () => {
                await api.setSetting("close_to_tray", v ? "on" : "off");
                setCloseToTray(v);
                return null;
              })
            }
          />
        </Row>
        <Row title="Check for updates automatically" hint="Looks for a new version when Kitsu opens and every few hours. You always choose when to install.">
          <Toggle
            label="Check for updates automatically"
            on={autoUpdate}
            onChange={(v) =>
              void run(async () => {
                await api.setSetting("auto_update", v ? "on" : "off");
                setAutoUpdate(v);
                return null;
              })
            }
          />
        </Row>
      </Section>

      <Section title="Playback">
        <Row title="Play the next episode" hint="Starts the next episode when one ends.">
          <Toggle label="Play the next episode" on={prefs.autoNext} onChange={(autoNext) => setPrefs({ autoNext })} />
        </Row>
        <Row title="Skip intros" hint="Jumps past the opening when the show has one.">
          <Toggle label="Skip intros" on={prefs.autoSkipIntro} onChange={(autoSkipIntro) => setPrefs({ autoSkipIntro })} />
        </Row>
        <Row title="Skip endings" hint="Jumps past the ending credits.">
          <Toggle label="Skip endings" on={prefs.autoSkipOutro} onChange={(autoSkipOutro) => setPrefs({ autoSkipOutro })} />
        </Row>
        <Row title="Playback style for movies and TV" hint="Faster starts quickly and plays smoothly on any PC. Sharper looks better but starts a bit slower.">
          <Segmented<Codec> label="Playback style" items={CODECS.map((c) => ({ id: c, label: CODEC_LABEL[c] }))} value={codec} onChange={setCodec} />
        </Row>
        <Row title="Picture fit" hint="How the video fills the window.">
          <Segmented<Fit> label="Picture fit" items={[{ id: "contain", label: "Fit" }, { id: "cover", label: "Fill" }, { id: "fill", label: "Stretch" }]} value={prefs.fit} onChange={(fit) => setPrefs({ fit })} />
        </Row>
      </Section>

      <Section title="Subtitles">
        <Row title="Language" hint="Chosen when a video has subtitles in this language.">
          <select
            aria-label="Subtitle language"
            value={LANGUAGES.some(([c]) => c === language) ? language : "en"}
            onChange={(e) => {
              setLanguage(e.target.value);
              void api.setSetting("subtitle_language", e.target.value).catch(() => {});
            }}
            className={select}
          >
            {LANGUAGES.map(([code, name]) => <option key={code} value={code}>{name}</option>)}
          </select>
        </Row>
        <Row title="Size">
          <Segmented<SubSize> label="Subtitle size" items={[{ id: "small", label: "Small" }, { id: "medium", label: "Medium" }, { id: "large", label: "Large" }]} value={prefs.subSize} onChange={(subSize) => setPrefs({ subSize })} />
        </Row>
        <Row title="Style">
          <Segmented<SubStyle> label="Subtitle style" items={[{ id: "outline", label: "Outline" }, { id: "box", label: "Box" }]} value={prefs.subStyle} onChange={(subStyle) => setPrefs({ subStyle })} />
        </Row>
      </Section>

      <Section title="Storage">
        <Row title="Saved videos" hint={used === null ? "Checking" : used === 0 ? "Nothing is stored." : `${sizeLabel(used)} on this PC.`}>
          <Button variant="secondary" onClick={clear}>Clear</Button>
        </Row>
        <Row title="Delete after watching" hint="Frees space when you leave a video. Off by default, so a video you watched again starts at once.">
          <Toggle
            label="Delete after watching"
            on={autoClear}
            onChange={(v) =>
              void run(async () => {
                await api.setSetting("auto_clear", v ? "on" : "off");
                setAutoClear(v);
                return null;
              })
            }
          />
        </Row>
      </Section>

      <Section title="Notifications">
        <Row title="New episode alerts" hint="Tells you when an episode of a show on your Watching list comes out. Works while Kitsu is open.">
          <Toggle
            label="New episode alerts"
            on={alerts}
            onChange={(v) =>
              void run(async () => {
                if (v && !(await allowAlerts())) return ALERTS_BLOCKED;
                await api.setSetting("notify_episodes", v ? "on" : "off");
                setAlerts(v);
                return v ? "Episode alerts are on" : "Episode alerts are off";
              })
            }
          />
        </Row>
        <Row title="Try it" hint="Sends a sample alert now.">
          <Button variant="secondary" onClick={() => void run(async () => { if (!(await allowAlerts())) return ALERTS_BLOCKED; testAlert(); return "Test alert sent. If you do not see it, check your system notification settings."; })}>Send test</Button>
        </Row>
      </Section>

      <Section title="Sharing">
        <Row title="Show on Discord" hint="Shows what you are watching on your Discord profile while Discord is open.">
          <Toggle
            label="Show on Discord"
            on={discord}
            onChange={(v) =>
              void run(async () => {
                await api.setSetting("discord_presence", v ? "on" : "off");
                setDiscord(v);
                if (!v) await api.clearPresence();
                return null;
              })
            }
          />
        </Row>
      </Section>

      <Section title="Your data">
        <Row title="Export history" hint="Save your list and progress to a file.">
          <Button variant="secondary" onClick={exportFile}>Export</Button>
        </Row>
        <Row title="Import history" hint="Bring your list and progress from another device.">
          <Button variant="secondary" onClick={importFile}>Import</Button>
        </Row>
      </Section>

      <Section title="About">
        <Row title="Kitsu" hint={version ? `Version ${version}` : undefined}>
          <span className="text-body text-text-muted">Anime, movies and TV in one place</span>
        </Row>
        <Row title="Updates" hint={updateLabel(updateState)}>
          <UpdateButton s={updateState} />
        </Row>
      </Section>

      {message && <p className="mt-6 text-body-l" role="status">{message}</p>}
      {error && <div className="mt-6"><ErrorLine error={error} /></div>}
    </div>
  );
}
