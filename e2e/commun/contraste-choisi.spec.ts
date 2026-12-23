// « Contraste » dans « Apparence » (#1009), au bureau et au téléphone : « Renforcé » applique
// les couleurs du contraste renforcé (#956) sans le réglage du système, dans les deux thèmes ;
// le choix est gardé, et appliqué dès le chargement. Les couleurs elles-mêmes, par le réglage
// du système : `bureau/contraste-renforce.spec.ts`.
import type { Page } from "@playwright/test";
import { contrastesFaibles, expect, ouvrirDemo, test } from "../outils";

async function ouvrirApparence(page: Page, mobile: boolean) {
  if (mobile) {
    await page.getByRole("button", { name: "Compte", exact: true }).tap();
    await page.getByRole("region", { name: "Compte" }).getByRole("button", { name: "Apparence" }).tap();
  } else {
    await page.getByRole("button", { name: "Mon compte", exact: true }).click();
    await page.getByRole("menuitem", { name: "Apparence", exact: true }).click();
  }
  return page.getByRole("dialog", { name: "Apparence" });
}

/** Une couleur du thème, telle que la page la calcule. */
const couleur = (page: Page, nom: string) =>
  page.evaluate((nom) => getComputedStyle(document.documentElement).getPropertyValue(nom).trim(), nom);

for (const theme of ["light", "dark"] as const) {
  test.describe(theme === "light" ? "thème clair" : "thème sombre", () => {
    test.use({ colorScheme: theme });

    test("« Renforcé » s'applique aussitôt, reste après un rechargement, et « Système » le retire", async ({
      page,
      depart,
      isMobile,
    }) => {
      await ouvrirDemo(page, depart);
      const habituel = await couleur(page, "--muted");
      let choix = (await ouvrirApparence(page, isMobile)).getByRole("group", { name: "Contraste" });
      await expect(choix.getByRole("radio", { name: /^Système/ })).toBeChecked();

      await choix.getByRole("radio", { name: /^Renforcé/ }).check();
      const renforce = await couleur(page, "--muted");
      expect(renforce).not.toBe(habituel);
      expect(await contrastesFaibles(page, '[role="dialog"]')).toEqual([]);

      // Dès le chargement, avant que la page s'affiche.
      await ouvrirDemo(page, depart);
      expect(await couleur(page, "--muted")).toBe(renforce);
      choix = (await ouvrirApparence(page, isMobile)).getByRole("group", { name: "Contraste" });
      await expect(choix.getByRole("radio", { name: /^Renforcé/ })).toBeChecked();
      await choix.getByRole("radio", { name: /^Système/ }).check();
      expect(await couleur(page, "--muted")).toBe(habituel);
    });
  });
}

test("« Système » suit le réglage du système, même quand il change", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const habituel = await couleur(page, "--muted");
  await page.emulateMedia({ contrast: "more" });
  await expect.poll(() => couleur(page, "--muted")).not.toBe(habituel);
  await page.emulateMedia({ contrast: "no-preference" });
  await expect.poll(() => couleur(page, "--muted")).toBe(habituel);
});
