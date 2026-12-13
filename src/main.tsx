import React from "react";
import ReactDOM from "react-dom/client";
import "@fontsource-variable/inter";
import "./styles.css";
import App from "./App";
import { isTauri } from "./lib/links";
import { initTheme } from "./lib/theme";

initTheme();

// Mac : la barre de titre du système est transparente (tauri.conf.json). Une
// bande aux couleurs de l’application la remplace ; elle déplace la fenêtre.
const macTitleBar = isTauri() && /Mac/.test(navigator.platform);
if (macTitleBar) document.documentElement.classList.add("mac-titlebar");

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    {macTitleBar && <div className="titlebar" data-tauri-drag-region="" />}
    <App />
  </React.StrictMode>,
);
