// Contrastes de la barre d'onglets, calculés sur les couleurs réellement rendues, en thème
// clair et en thème sombre : 4,5:1 pour le texte, 3:1 pour les contours et les icônes.

import { type Page } from "@playwright/test";
import { contraste, expect, onglet, ouvrir, test, type Scenario } from "./outils";

async function ouvrirEn(page: Page, scenario: Scenario, theme: "light" | "dark") {
  await page.emulateMedia({ colorScheme: theme });
  await ouvrir(page, scenario);
  await expect(page.locator("html")).toHaveAttribute("data-theme", theme);
}

for (const [theme, nom] of [
  ["light", "clair"],
  ["dark", "sombre"],
] as const) {
  test.describe(`thème ${nom}`, () => {
    test("les textes des onglets : 4,5:1 au moins", async ({ page }) => {
      await ouvrirEn(page, "cinq", theme);
      const mesures = {
        "onglet au repos": await contraste(onglet(page, "Liste des tâches").locator(".coque-titre")),
        "onglet devant": await contraste(onglet(page, "Studio").locator(".coque-titre")),
        "détail de l'onglet devant": await contraste(onglet(page, "Studio").locator(".coque-detail")),
        "onglet du chat": await contraste(onglet(page, "Chat").locator(".coque-titre")),
        "pastille d'un onglet": await contraste(onglet(page, "Compte rendu").locator(".coque-pastille")),
        "pastille du chat": await contraste(onglet(page, "Chat").locator(".coque-pastille")),
      };
      for (const [quoi, rapport] of Object.entries(mesures)) expect(rapport, `${quoi} (${nom})`).toBeGreaterThanOrEqual(4.5);
    });

    test("les icônes, les boutons et les contours : 3:1 au moins", async ({ page }) => {
      await ouvrirEn(page, "cinq", theme);
      const tab = onglet(page, "Studio");
      await tab.focus();
      await page.keyboard.press("ArrowRight");
      await page.keyboard.press("ArrowLeft");
      const mesures = {
        "épingle pressée": await contraste(page.getByRole("button", { name: "Épingler l’onglet Studio", exact: true })),
        "croix de l'onglet devant": await contraste(page.getByRole("button", { name: /^Fermer l’onglet Studio/ })),
        "croix d'un onglet au repos": await contraste(page.getByRole("button", { name: "Fermer l’onglet Liste des tâches" })),
        "contour de l'onglet devant": await contraste(tab, "borderTopColor"),
        "contour du focus": await contraste(tab, "outlineColor"),
        "icône d'un onglet au repos": await contraste(onglet(page, "Liste des tâches")),
      };
      await expect(tab).toBeFocused();
      expect(await tab.evaluate((el) => getComputedStyle(el).outlineStyle)).not.toBe("none");
      for (const [quoi, rapport] of Object.entries(mesures)) expect(rapport, `${quoi} (${nom})`).toBeGreaterThanOrEqual(3);
    });

    test("l'alerte d'un onglet et la marque du chat", async ({ page }) => {
      await ouvrirEn(page, "alerte", theme);
      await expect(page.locator(".coque-alerte")).toBeVisible();
      expect(await contraste(page.locator(".coque-alerte")), `alerte (${nom})`).toBeGreaterThanOrEqual(4.5);
      await ouvrirEn(page, "attention", theme);
      await expect(page.locator(".coque-marque")).toBeVisible();
      expect(await contraste(page.locator(".coque-marque")), `marque du chat (${nom})`).toBeGreaterThanOrEqual(3);
    });

    test("l'état vide et la question avant d'entrer", async ({ page }) => {
      await ouvrirEn(page, "seances", theme);
      const panneau = page.getByRole("tabpanel");
      expect(await contraste(panneau.locator(".coque-vide-phrase")), `phrase (${nom})`).toBeGreaterThanOrEqual(4.5);
      expect(await contraste(panneau.getByRole("button").first()), `bouton (${nom})`).toBeGreaterThanOrEqual(4.5);
      await panneau.getByRole("button", { name: "Ouvrir la séance Accueil des arrivants" }).click();
      const question = panneau.getByRole("group", { name: "Avant de continuer" });
      expect(await contraste(question.getByRole("alert")), `question (${nom})`).toBeGreaterThanOrEqual(4.5);
    });
  });
}
