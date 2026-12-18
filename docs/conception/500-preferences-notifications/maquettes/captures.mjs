// Captures de la maquette du ticket #500, en clair et en sombre.
//
//   npm run dev -- --port 1437 --strictPort      (le mode démo, dans un autre terminal)
//   node docs/conception/500-preferences-notifications/maquettes/captures.mjs
//
// Deux sortes d'images, rangées dans ../captures/ :
//   - les planches (bureau.html, telephone.html) : tous les états côte à côte ;
//   - « en situation » : la fenêtre et la feuille posées par-dessus le mode démo, sans
//     toucher au code de l'app (le script les ajoute à la page ouverte).
// Variables : ALPAGA_DEMO (adresse du mode démo, http://localhost:1437 par défaut).

import { chromium, devices } from "@playwright/test";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const ici = dirname(fileURLToPath(import.meta.url));
const sortie = join(ici, "..", "captures");
const demo = process.env.ALPAGA_DEMO ?? "http://localhost:1437";
const planches = `${demo}/docs/conception/500-preferences-notifications/maquettes`;

// Le Chromium de Playwright s'il est installé, sinon le Chrome de la machine.
const navigateur = await chromium.launch().catch(() => chromium.launch({ channel: "chrome" }));
const garde = setTimeout(() => {
  console.error("captures : trop long, arrêt");
  process.exit(1);
}, 120_000);

const THEMES = [
  { nom: "clair", colorScheme: "light" },
  { nom: "sombre", colorScheme: "dark" },
];

async function poser(page, html) {
  await page.addStyleTag({ path: join(ici, "maquette.css") });
  await page.addScriptTag({ path: join(ici, "maquette.js") });
  await page.evaluate((appel) => {
    const [genre, nom] = appel.split(":");
    document.body.insertAdjacentHTML("beforeend", window.Maquette500[genre](nom));
  }, html);
  await page.waitForTimeout(300);
}

try {
  for (const theme of THEMES) {
    // Planches.
    for (const [fichier, largeur] of [
      ["bureau", 1240],
      ["telephone", 1320],
    ]) {
      const contexte = await navigateur.newContext({
        viewport: { width: largeur, height: 900 },
        deviceScaleFactor: 1.5,
        locale: "fr-FR",
      });
      const page = await contexte.newPage();
      await page.goto(`${planches}/${fichier}.html?theme=${theme.nom}`);
      await page.evaluate(() => document.fonts.ready);
      await page.locator("[data-bascule-theme]").evaluate((b) => b.remove());
      await page.screenshot({ path: join(sortie, `${fichier}-etats-${theme.nom}.png`), fullPage: true });
      await contexte.close();
    }

    // Bureau, en situation : la fenêtre par-dessus #général.
    const bureau = await navigateur.newContext({
      viewport: { width: 1280, height: 800 },
      deviceScaleFactor: 2,
      colorScheme: theme.colorScheme,
      locale: "fr-FR",
    });
    const page = await bureau.newPage();
    await page.goto(demo);
    await page.getByRole("button", { name: "Mon compte" }).waitFor();
    await poser(page, "fenetre:defaut");
    await page.screenshot({ path: join(sortie, `bureau-situation-${theme.nom}.png`) });
    await bureau.close();

    // Téléphone, en situation : la feuille par-dessus #général.
    const { defaultBrowserType: _, ...iphone } = devices["iPhone 15"];
    const telephone = await navigateur.newContext({ ...iphone, colorScheme: theme.colorScheme, locale: "fr-FR" });
    const ecran = await telephone.newPage();
    await ecran.goto(`${demo}/?mobile`);
    await ecran.getByRole("button", { name: "général", exact: true }).click();
    await ecran.locator(".m-head-room").waitFor();
    await ecran.waitForTimeout(400);
    await poser(ecran, "feuille:defaut");
    await ecran.screenshot({ path: join(sortie, `telephone-situation-${theme.nom}.png`) });
    await telephone.close();
  }
  console.log(`captures écrites dans ${sortie}`);
} finally {
  clearTimeout(garde);
  await navigateur.close();
}
