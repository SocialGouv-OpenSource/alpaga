// Captures de chaque scénario de la barre d'onglets : clair, sombre, et à 200 %. Elles ne
// vont pas dans le dépôt : `CAPTURES_COQUE=<dossier>` dit où les ranger ; sans lui, rien n'est fait.
// Prises dans WebKit, le moteur de l'app sur le Mac.

import { type Page } from "@playwright/test";
import { SCENARIOS, type Scenario, expect, ouvrir, test } from "./outils";

const DOSSIER = process.env.CAPTURES_COQUE;

/** Ce que le scénario montre de lui-même, une fois ouvert. */
async function poser(page: Page, scenario: Scenario) {
  if (scenario === "attention") await expect(page.locator(".coque-marque")).toBeVisible();
  if (scenario === "alerte") await expect(page.locator(".coque-alerte")).toBeVisible();
  if (scenario === "refus") {
    await page.getByRole("button", { name: /Rejoindre l’appel/ }).click();
    await expect(page.getByRole("group", { name: "Un appel est déjà ouvert" })).toBeVisible();
  }
}

test.describe("captures", () => {
  test.skip(!DOSSIER, "CAPTURES_COQUE n'est pas donné");
  test.skip(({ browserName }) => browserName !== "webkit", "prises dans WebKit seulement");

  for (const scenario of SCENARIOS) {
    for (const [theme, nom] of [
      ["light", "clair"],
      ["dark", "sombre"],
    ] as const) {
      test(`${scenario}, thème ${nom}`, async ({ page }) => {
        await page.emulateMedia({ colorScheme: theme, reducedMotion: "reduce" });
        // Douze onglets : à la largeur minimale de la fenêtre.
        await page.setViewportSize({ width: scenario === "douze" ? 960 : 1280, height: 720 });
        await ouvrir(page, scenario);
        await poser(page, scenario);
        await page.screenshot({ path: `${DOSSIER}/${scenario}-${nom}.png` });
      });
    }
  }

  // À 200 % : le texte agrandi deux fois dans une fenêtre de 960 px.
  test.describe("à 200 %", () => {
    test.use({ viewport: { width: 480, height: 360 }, deviceScaleFactor: 2 });
    for (const scenario of SCENARIOS) {
      test(`${scenario}, à 200 %`, async ({ page }) => {
        await page.emulateMedia({ colorScheme: "light", reducedMotion: "reduce" });
        await ouvrir(page, scenario);
        await poser(page, scenario);
        await page.screenshot({ path: `${DOSSIER}/${scenario}-clair-200.png` });
      });
    }
  });

  test("question avant d'entrer, depuis l'onglet vide", async ({ page }) => {
    await page.emulateMedia({ colorScheme: "light", reducedMotion: "reduce" });
    await page.setViewportSize({ width: 1280, height: 720 });
    await ouvrir(page, "seances");
    await page.getByRole("button", { name: "Ouvrir la séance Accueil des arrivants" }).click();
    await expect(page.getByRole("group", { name: "Avant de continuer" })).toBeFocused();
    await page.screenshot({ path: `${DOSSIER}/seances-question-clair.png` });
  });
});
