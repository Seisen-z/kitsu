import { forgetOldSoundSync } from "./mirror";
import "@fontsource/bricolage-grotesque/600.css";
import "@fontsource/bricolage-grotesque/700.css";
import "@fontsource/hanken-grotesk/400.css";
import "@fontsource/hanken-grotesk/500.css";
import "@fontsource/hanken-grotesk/600.css";
import React from "react";
import ReactDOM from "react-dom/client";
import { App } from "./App";
import { loadImageBase } from "./api";
import "./styles.css";

forgetOldSoundSync();

// The picture cache address is asked for first (it is local and instant), so every image uses it from the start.
void loadImageBase().finally(() => {
  ReactDOM.createRoot(document.getElementById("root")!).render(
    <React.StrictMode>
      <App />
    </React.StrictMode>,
  );
});
