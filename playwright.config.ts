// Essais dans de vrais moteurs de navigateur (#137), sur le mode démo de l'app
// construite : rôles et noms accessibles, ordre et visibilité du focus, fenêtres.
// Chromium tient lieu de Windows (WebView2) et d'Android, WebKit de l'app Mac et
// de l'iPhone. Ni vidéo ni trace, et des captures seulement pour les références
// de l'aspect (#119), rangées dans `e2e/captures/<projet>/`.
//
//   npx playwright install --only-shell chromium webkit   (une fois par machine)
//   npm run test:navigateurs                              (build, puis essais)

import { defineConfig, devices } from "@playwright/test";
import type { Options } from "./e2e/outils";

// Un port par copie de travail, tiré de son chemin : deux sessions peuvent lancer
// leurs essais en même temps sans se gêner. Il reste sous les ports éphémères
// (32768 et au-delà sous Linux, 49152 sous macOS et Windows) : une connexion
// sortante ne peut pas l'occuper au moment où les essais démarrent (#310).
let empreinte = 5381;
for (const c of process.cwd())
  empreinte = (empreinte * 33 + c.charCodeAt(0)) >>> 0;
const PORT = 30000 + (empreinte % 2000);

const BUREAU = ["bureau/**/*.spec.ts", "commun/**/*.spec.ts"];
const TELEPHONE = ["telephone/**/*.spec.ts", "commun/**/*.spec.ts"];

export default defineConfig<Options>({
  testDir: "e2e",
  fullyParallel: true,
  forbidOnly: !!process.env.CI,
  reporter: "list",
  // Captures de référence (#119) : une image par vue, thème et projet, à la taille
  // CSS de la fenêtre, sans le suffixe du système (elles ne sont faites que sur Mac).
  // Seuil de 0,02 par pixel : d'un lancement à l'autre, le bord de quelques lettres
  // varie d'un niveau de couleur sur 255 (écart de 0,004 au plus), qu'il ignore ; il
  // voit un fond éclairci de 6 niveaux. Celui de Playwright, 0,2, laisserait passer
  // un gris éclairci de 50 niveaux.
  expect: {
    // Sous Linux, d'un runner à l'autre, un pixel isolé peut différer (#418) : jusqu'à 30
    // pixels (0,003 % d'une capture de bureau) sont tolérés, très en dessous d'un vrai changement.
    toHaveScreenshot: {
      pathTemplate: "{testDir}/captures/{projectName}/{arg}{ext}",
      scale: "css",
      threshold: 0.02,
      maxDiffPixels: 30,
    },
  },
  use: {
    baseURL: `http://127.0.0.1:${PORT}`,
    locale: "fr-FR",
    screenshot: "off",
    video: "off",
    // Une trace seulement quand on la demande (« Essai répété » : PLAYWRIGHT_TRACE=1), pour un échec rare.
    trace: process.env.PLAYWRIGHT_TRACE ? "retain-on-failure" : "off",
  },
  projects: [
    // Windows : WebView2, sans la barre du haut.
    {
      name: "bureau-chromium",
      testMatch: BUREAU,
      use: { ...devices["Desktop Chrome"] },
    },
    // Mac : WKWebView, avec la barre du haut d'Alpaga (`?mac` la montre dans un navigateur).
    {
      name: "bureau-webkit",
      testMatch: BUREAU,
      use: { ...devices["Desktop Safari"], depart: "/?mac" },
    },
    // Téléphone : l'interface mobile, choisie d'après le navigateur.
    {
      name: "iphone-webkit",
      testMatch: TELEPHONE,
      use: { ...devices["iPhone 15"] },
    },
    {
      name: "android-chromium",
      testMatch: TELEPHONE,
      use: { ...devices["Pixel 7"] },
    },
  ],
  // Sert le build de `dist/` : `npm run test:navigateurs` le refait avant.
  webServer: {
    command: `npx vite preview --host 127.0.0.1 --port ${PORT} --strictPort`,
    url: `http://127.0.0.1:${PORT}`,
    reuseExistingServer: false,
    timeout: 60_000,
  },
});
