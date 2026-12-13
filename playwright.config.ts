// Essais dans de vrais moteurs de navigateur (#137), sur le mode démo de l'app
// construite : rôles et noms accessibles, ordre et visibilité du focus, fenêtres.
// Chromium tient lieu de Windows (WebView2) et d'Android, WebKit de l'app Mac et
// de l'iPhone. Ni capture d'écran, ni vidéo, ni trace.
//
//   npx playwright install --only-shell chromium webkit   (une fois par machine)
//   npm run test:navigateurs                              (build, puis essais)

import { defineConfig, devices } from "@playwright/test";
import type { Options } from "./e2e/outils";

// Un port par copie de travail, tiré de son chemin : deux sessions peuvent lancer
// leurs essais en même temps sans se gêner.
let empreinte = 5381;
for (const c of process.cwd()) empreinte = (empreinte * 33 + c.charCodeAt(0)) >>> 0;
const PORT = 41000 + (empreinte % 2000);

const BUREAU = ["bureau/**/*.spec.ts", "commun/**/*.spec.ts"];
const TELEPHONE = ["telephone/**/*.spec.ts", "commun/**/*.spec.ts"];

export default defineConfig<Options>({
  testDir: "e2e",
  fullyParallel: true,
  forbidOnly: !!process.env.CI,
  reporter: "list",
  use: {
    baseURL: `http://127.0.0.1:${PORT}`,
    locale: "fr-FR",
    screenshot: "off",
    video: "off",
    trace: "off",
  },
  projects: [
    // Windows : WebView2, sans la barre du haut.
    { name: "bureau-chromium", testMatch: BUREAU, use: { ...devices["Desktop Chrome"] } },
    // Mac : WKWebView, avec la barre du haut d'Alpaga (`?mac` la montre dans un navigateur).
    { name: "bureau-webkit", testMatch: BUREAU, use: { ...devices["Desktop Safari"], depart: "/?mac" } },
    // Téléphone : l'interface mobile, choisie d'après le navigateur.
    { name: "iphone-webkit", testMatch: TELEPHONE, use: { ...devices["iPhone 15"] } },
    { name: "android-chromium", testMatch: TELEPHONE, use: { ...devices["Pixel 7"] } },
  ],
  // Sert le build de `dist/` : `npm run test:navigateurs` le refait avant.
  webServer: {
    command: `npx vite preview --host 127.0.0.1 --port ${PORT} --strictPort`,
    url: `http://127.0.0.1:${PORT}`,
    reuseExistingServer: false,
    timeout: 60_000,
  },
});
