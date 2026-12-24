// Largeur de la conversation (#1007), comme « Affichage du canal » dans Mattermost : dans
// « Apparence », « Centrée » met messages et zone de saisie dans une colonne au milieu. Le
// choix reste après un rechargement ; « Pleine largeur » rend toute la largeur.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

test.use({ viewport: { width: 1600, height: 900 } });

async function choisir(page: Page, largeur: "Pleine largeur" | "Centrée") {
  await page.getByRole("button", { name: "Mon compte", exact: true }).click();
  await page.getByRole("menuitem", { name: "Apparence", exact: true }).click();
  const fenetre = page.getByRole("dialog", { name: "Apparence" });
  await fenetre
    .getByRole("group", { name: "Largeur de la conversation" })
    .getByRole("radio", { name: new RegExp(`^${largeur}`) })
    .check();
  await page.keyboard.press("Escape");
  await expect(fenetre).toHaveCount(0);
}

/** Marges à gauche et à droite d'un élément, dans la zone principale. */
async function marges(page: Page, selecteur: string) {
  const zone = (await page.getByRole("main").boundingBox())!;
  const el = (await page.getByRole("main").locator(selecteur).first().boundingBox())!;
  return { largeur: el.width, gauche: el.x - zone.x, droite: zone.x + zone.width - (el.x + el.width) };
}

test("centrée : messages et zone de saisie au milieu ; gardé au rechargement", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const pleine = await marges(page, ".msg[data-id]");
  expect(pleine.largeur).toBeGreaterThan(1000);

  await choisir(page, "Centrée");
  for (const selecteur of [".msg[data-id]", ".composer"]) {
    const { largeur, gauche, droite } = await marges(page, selecteur);
    expect(largeur, selecteur).toBeLessThanOrEqual(800);
    expect(Math.abs(gauche - droite), `${selecteur} au milieu`).toBeLessThan(2);
  }

  await page.reload();
  await expect(page.getByRole("main")).toHaveClass(/\bcentered\b/);
  expect((await marges(page, ".msg[data-id]")).largeur).toBeLessThanOrEqual(800);

  await choisir(page, "Pleine largeur");
  expect((await marges(page, ".msg[data-id]")).largeur).toBeGreaterThan(1000);
});
