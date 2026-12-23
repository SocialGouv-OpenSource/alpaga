// Les essais de la barre d'onglets dans de
// vrais moteurs de navigateur, sur sa simulation (`?onglets=…`). À part de la configuration
// du chat, qu'ils ne touchent pas : même build, un autre port, un seul dossier.
//
//   npm run build
//   npx playwright test -c e2e/coque/playwright.config.ts --project coque-chromium
//   npx playwright test -c e2e/coque/playwright.config.ts --project coque-webkit
//
// CAPTURES_COQUE=<dossier> : range aussi une capture de chaque scénario dans ce dossier, hors
// du dépôt.

import { defineConfig, devices } from "@playwright/test";

// Un port par copie de travail, sous les ports éphémères, et hors de la plage des essais du chat.
let empreinte = 5381;
for (const c of process.cwd()) empreinte = (empreinte * 33 + c.charCodeAt(0)) >>> 0;
const PORT = 32100 + (empreinte % 500);

export default defineConfig({
  testDir: ".",
  testMatch: "*.spec.ts",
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
    { name: "coque-chromium", use: { ...devices["Desktop Chrome"] } },
    // Le moteur de l'app sur le Mac.
    { name: "coque-webkit", use: { ...devices["Desktop Safari"] } },
  ],
  webServer: {
    command: `npx vite preview --host 127.0.0.1 --port ${PORT} --strictPort`,
    // Le build est à la racine du dépôt, d'où les essais se lancent.
    cwd: process.cwd(),
    url: `http://127.0.0.1:${PORT}`,
    reuseExistingServer: false,
    timeout: 60_000,
  },
});
