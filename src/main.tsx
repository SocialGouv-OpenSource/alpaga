import React, { lazy, Suspense } from "react";
import ReactDOM from "react-dom/client";
import "@fontsource-variable/inter";
import "./styles.css";
import App from "./App";
import { SkipLinks } from "./components/SkipLinks";
import { TopBar } from "./components/TopBar";
import { isTauri } from "./lib/links";
import { initTheme } from "./lib/theme";
import { IS_MOBILE } from "./mobile/platform";

initTheme();

// Téléphone : interface mobile, chargée à part (le bureau ne la télécharge pas).
const MobileApp = lazy(() => import("./mobile/MobileApp"));
if (IS_MOBILE) document.documentElement.classList.add("mobile");

// Mac : la barre de titre du système est transparente (tauri.conf.json) ; la
// barre du haut d’Alpaga prend sa place (TopBar). Dans le navigateur, `?mac` la
// montre avec des boutons de fenêtre dessinés, pour les maquettes. Windows et
// Linux gardent la barre du système.
const simulatedMac = !isTauri() && new URLSearchParams(location.search).has("mac");
const topBar = !IS_MOBILE && ((isTauri() && /Mac/.test(navigator.platform)) || simulatedMac);
if (topBar) document.documentElement.classList.add("has-topbar");

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    {!IS_MOBILE && <SkipLinks />}
    {topBar && <TopBar simulated={simulatedMac} />}
    {IS_MOBILE ? (
      <Suspense fallback={null}>
        <MobileApp />
      </Suspense>
    ) : (
      <App />
    )}
  </React.StrictMode>,
);
