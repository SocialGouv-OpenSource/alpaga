import React, { lazy, Suspense } from "react";
import ReactDOM from "react-dom/client";
import "@fontsource-variable/inter";
import "./styles.css";
// Les feuilles des composants, après les variables et les styles communs (#412).
import "./components/index.css";
import App from "./App";
import { monterOnglets } from "./coque/montage";
import { AppProtection } from "./components/Protection";
import { SkipLinks } from "./components/SkipLinks";
import { TopBar } from "./components/TopBar";
import { isTauri } from "./lib/links";
import { onCaughtError, watchPageErrors } from "./lib/pageErrors";
import { initTheme } from "./lib/theme";
import { IS_MOBILE } from "./mobile/platform";
import { followSystemTextSize } from "./mobile/textsize";

// Les erreurs de la page, avant tout affichage (#1694). Dans le navigateur, il n’y a pas de moteur.
if (isTauri()) watchPageErrors();

initTheme();

// Glisser-déposer (#146) : un fichier lâché hors d’une zone de dépôt ne doit
// pas remplacer l’app par son contenu.
const carriesFiles = (e: DragEvent) => e.dataTransfer?.types.includes("Files") ?? false;
window.addEventListener("dragover", (e) => {
  if (!carriesFiles(e) || e.defaultPrevented) return;
  e.preventDefault();
  if (e.dataTransfer) e.dataTransfer.dropEffect = "none";
});
window.addEventListener("drop", (e) => {
  if (carriesFiles(e)) e.preventDefault();
});

// Téléphone : interface mobile, chargée à part (le bureau ne la télécharge pas).
const MobileApp = lazy(() => import("./mobile/MobileApp"));
if (IS_MOBILE) document.documentElement.classList.add("mobile");
// iPhone : la taille du texte choisie dans les Réglages (#953).
if (IS_MOBILE) followSystemTextSize();

// Mac : la barre de titre du système est transparente (tauri.conf.json) ; la
// barre du haut d’Alpaga prend sa place (TopBar). Dans le navigateur, `?mac` la
// montre avec des boutons de fenêtre dessinés, pour les maquettes. Windows et
// Linux gardent la barre du système.
const simulatedMac = !isTauri() && new URLSearchParams(location.search).has("mac");
const topBar = !IS_MOBILE && ((isTauri() && /Mac/.test(navigator.platform)) || simulatedMac);
if (topBar) document.documentElement.classList.add("has-topbar");

// La barre d’onglets de la fenêtre, à côté du chat ; rien si aucune intégration n’est allumée.
monterOnglets();

ReactDOM.createRoot(document.getElementById("root") as HTMLElement, isTauri() ? { onCaughtError } : undefined).render(
  <React.StrictMode>
    <AppProtection>
      {!IS_MOBILE && <SkipLinks />}
      {topBar && <TopBar simulated={simulatedMac} />}
      {IS_MOBILE ? (
        <Suspense fallback={null}>
          <MobileApp />
        </Suspense>
      ) : (
        <App />
      )}
    </AppProtection>
  </React.StrictMode>,
);
