// Liens des messages au doigt (#245) : sans survol, l'adresse d'un lien ne se lit pas
// avant de l'ouvrir. Une feuille montre le site où il mène et son adresse complète :
// au toucher, quand le texte du lien ne montre pas ce site ; à l'appui long, toujours.
import type { Page } from "@playwright/test";
import { expect, immobile, ouvrirDemo, test } from "../outils";

type Suivi = Window & { ouverts: string[] };

/** Retient les liens ouverts (la démo les ouvre par window.open), sans ouvrir d'onglet. */
async function suivreOuvertures(page: Page) {
  await page.addInitScript(() => {
    const w = window as unknown as Suivi;
    w.ouverts = [];
    window.open = (url) => {
      w.ouverts.push(String(url));
      return null;
    };
  });
}
const ouverts = (page: Page) => page.evaluate(() => (window as unknown as Suivi).ouverts);

/** Ouvre #équipe-produit : un lien titré « Feuille de route 2027 », et une adresse nue. */
async function canalProduit(page: Page, depart: string) {
  await suivreOuvertures(page);
  await ouvrirDemo(page, depart);
  await page.getByRole("region", { name: "Canaux" }).getByRole("button", { name: /^équipe-produit(,|$)/ }).tap();
  const ecran = page.getByRole("region", { name: "#équipe-produit", exact: true });
  await expect(ecran).toBeVisible();
  return ecran;
}

const feuille = (page: Page) => page.getByRole("dialog", { name: "Adresse du lien" });
const GRIST = "https://grist.numerique.gouv.fr/o/dnum/hK3sT9pQ/Feuille-de-route-2027";
const VISIO = "https://visio.numerique.gouv.fr/dmo-vend-red";

test("un lien titré : sa feuille montre le site et l'adresse, puis l'ouvre", async ({ page, depart }) => {
  const ecran = await canalProduit(page, depart);
  await ecran.getByRole("link", { name: "Feuille de route 2027" }).tap();
  await expect(feuille(page)).toBeVisible();
  await expect(feuille(page).locator(".m-sheet-link-site")).toHaveText("grist.numerique.gouv.fr");
  await expect(feuille(page)).toContainText(GRIST);
  expect(await ouverts(page)).toEqual([]);
  const ouvrir = feuille(page).getByRole("button", { name: "Ouvrir dans le navigateur" });
  // Un lecteur d'écran entend aussi où mène le lien.
  await expect(ouvrir).toHaveAccessibleDescription(/Ce lien mène vers grist\.numerique\.gouv\.fr/);
  await ouvrir.tap();
  await expect(feuille(page)).toBeHidden();
  expect(await ouverts(page)).toEqual([GRIST]);
});

test("une adresse nue s'ouvre au toucher ; l'appui long montre sa feuille sans l'ouvrir", async ({ page, depart }) => {
  const ecran = await canalProduit(page, depart);
  const lien = ecran.getByRole("link", { name: VISIO });
  await lien.tap();
  await expect.poll(() => ouverts(page)).toEqual([VISIO]);
  await expect(feuille(page)).toBeHidden();
  // Appui long, comme au doigt, sur le début du lien : l'adresse passe à la ligne.
  // Sa place se mesure une fois l'écran immobile (#727).
  await immobile(page);
  const debut = await lien.evaluate((a) => {
    const r = a.getClientRects()[0];
    return { x: r.x + 8, y: r.y + r.height / 2 };
  });
  await page.mouse.move(debut.x, debut.y);
  await page.mouse.down();
  await expect(feuille(page)).toBeVisible();
  await page.mouse.up();
  await expect(feuille(page).locator(".m-sheet-link-site")).toHaveText("visio.numerique.gouv.fr");
  await feuille(page).getByRole("button", { name: "Annuler" }).tap();
  await expect(feuille(page)).toBeHidden();
  // Le doigt levé n'a pas ouvert le lien une seconde fois.
  expect(await ouverts(page)).toEqual([VISIO]);
});
