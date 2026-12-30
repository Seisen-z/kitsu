import { getCurrentWindow } from "@tauri-apps/api/window";
import { useEffect, useState } from "react";
import { Titlebar } from "./components/Titlebar";
import { Sidebar } from "./components/Sidebar";
import { GrainFilter } from "./components/ui";
import { useEpisodeAlerts } from "./alerts";
import { UpdateWatcher } from "./updates";
import { AlertToasts } from "./components/AlertToasts";
import { NavProvider, useNav } from "./nav";
import { Discover } from "./screens/Discover";
import { Cinema } from "./screens/Cinema";
import { Credit } from "./screens/Credit";
import { Movies } from "./screens/Movies";
import { Info } from "./screens/Info";
import { Latest } from "./screens/Latest";
import { Random } from "./screens/Random";
import { Details } from "./screens/Details";
import { Home } from "./screens/Home";
import { Player } from "./screens/Player";
import { Schedule } from "./screens/Schedule";
import { Search } from "./screens/Search";
import { Settings } from "./screens/Settings";
import { Watchlist } from "./screens/Watchlist";
import { Downloads } from "./screens/Downloads";

function Screen() {
  const { route } = useNav();
  switch (route.name) {
    case "home": return <Home />;
    case "search": return <Search key={`${route.scope ?? "anime"}-${route.query ?? ""}`} initialQuery={route.query} scope={route.scope} />;
    case "movies": return <Movies />;
    case "cinema": return <Cinema key={`${route.kind}-${route.genre ?? ""}`} kind={route.kind} initialGenre={route.genre ?? null} />;
    case "discover":
      return (
        <Discover
          key={`${route.genre ?? ""}-${route.tag ?? ""}-${route.format ?? ""}-${route.status ?? ""}-${route.sort ?? ""}`}
          initialGenre={route.genre ?? null}
          initialTag={route.tag ?? null}
          initialFormat={route.format ?? null}
          initialStatus={route.status ?? null}
          initialSort={route.sort ?? null}
          initialTitle={route.title}
        />
      );
    case "latest": return <Latest />;
    case "random": return <Random />;
    case "info": return <Info key={route.page} page={route.page} />;
    case "schedule": return <Schedule />;
    case "watchlist": return <Watchlist />;
    case "downloads": return <Downloads />;
    case "settings": return <Settings />;
    case "credit": return <Credit key={`${route.id}-${route.person}`} id={route.id} name={route.person} />;
    case "details": return <Details key={route.id} id={route.id} episode={route.episode} />;
    case "player": return <Player key={`${route.episode}-${route.input}`} anime={route.anime} episode={route.episode} input={route.input} />;
  }
}

function Shell() {
  const { route } = useNav();
  useEpisodeAlerts();
  const player = route.name === "player";
  const [fullscreen, setFullscreen] = useState(false);

  useEffect(() => {
    const win = getCurrentWindow();
    let live = true;
    const sync = () => {
      void win.isFullscreen().then((f) => live && setFullscreen(f), () => {});
    };
    const onChange = (e: Event) => setFullscreen(Boolean((e as CustomEvent<boolean>).detail));
    sync();
    const off = win.onResized(sync);
    window.addEventListener("kitsu:fullscreen", onChange);
    return () => {
      live = false;
      void off.then((f) => f());
      window.removeEventListener("kitsu:fullscreen", onChange);
    };
  }, []);

  useEffect(() => {
    if (!player && fullscreen) {
      setFullscreen(false);
      void getCurrentWindow().setFullscreen(false).catch(() => {});
    }
  }, [player, fullscreen]);

  return (
    <div className={`flex h-screen flex-col overflow-hidden text-text ${player ? "bg-transparent" : "bg-bg"}`}>
      {!fullscreen && (
        <div className="bg-bg">
          <Titlebar />
        </div>
      )}
      <div className="flex min-h-0 flex-1">
        {!player && <Sidebar />}
        {/* Remount on screen change so each one fades in. */}
        <main key={route.name} className="screen-in min-w-0 flex-1 overflow-y-auto">
          <Screen />
        </main>
      </div>
    </div>
  );
}

export function App() {
  return (
    <NavProvider>
      <GrainFilter />
      <Shell />
      <UpdateWatcher />
      <AlertToasts />
    </NavProvider>
  );
}
