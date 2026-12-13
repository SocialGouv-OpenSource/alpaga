import React, { lazy, Suspense } from "react";
import ReactDOM from "react-dom/client";
import "@fontsource-variable/inter";
import "./styles.css";
import App from "./App";
import { isTauri } from "./lib/links";
import { initTheme } from "./lib/theme";
import { IS_MOBILE } from "./mobile/platform";

initTheme();

// Téléphone : interface mobile, chargée à part (le bureau ne la télécharge pas).
const MobileApp = lazy(() => import("./mobile/MobileApp"));
if (IS_MOBILE) document.documentElement.classList.add("mobile");

// Mac : la barre de titre du système est transparente (tauri.conf.json). Une
// bande aux couleurs de l’application la remplace ; elle déplace la fenêtre.
const macTitleBar = !IS_MOBILE && isTauri() && /Mac/.test(navigator.platform);
if (macTitleBar) document.documentElement.classList.add("mac-titlebar");

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    {macTitleBar && <div className="titlebar" data-tauri-drag-region="" />}
    {IS_MOBILE ? (
      <Suspense fallback={null}>
        <MobileApp />
      </Suspense>
    ) : (
      <App />
    )}
  </React.StrictMode>,
);
