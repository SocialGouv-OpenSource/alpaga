// Position partagée (#782, #892) : la carte « Position partagée » d'un message, au bureau et au
// téléphone. La démo en a deux dans la conversation avec Nadia Haddad : celle d'un téléphone,
// avec sa précision (#881 : « à 30 m près », sans « {N} »), et un lieu choisi, sans précision.
// Aucune carte n'est chargée : le bouton ouvre OpenStreetMap, et seulement au clic.
import type { Locator, Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const toucher = (cible: Locator, mobile: boolean) => (mobile ? cible.tap() : cible.click());

/** La conversation : la zone principale au bureau, sa page au téléphone. */
const conversation = (page: Page, mobile: boolean, nom: RegExp) =>
  mobile ? page.getByRole("region", { name: nom }) : page.getByRole("main", { name: nom });

/** Retient les liens ouverts (la démo les ouvre par window.open), sans ouvrir d'onglet. */
async function retenirLesLiens(page: Page) {
  await page.addInitScript(() => {
    const ouverts: string[] = [];
    (window as unknown as { liensOuverts: string[] }).liensOuverts = ouverts;
    window.open = (url) => {
      ouverts.push(String(url));
      return null;
    };
  });
}
const liensOuverts = (page: Page) =>
  page.evaluate(() => (window as unknown as { liensOuverts: string[] }).liensOuverts);

test("position partagée : titre, coordonnées, précision et lien vers OpenStreetMap", async ({ page, depart, isMobile }) => {
  await retenirLesLiens(page);
  await ouvrirDemo(page, depart);
  // La liste des canaux : son nom s'affiche aussi sur ses messages de #général.
  const liste = page.getByRole(isMobile ? "region" : "navigation", { name: "Canaux" });
  await toucher(liste.getByRole("button", { name: /^Nadia Haddad(,|$)/ }), isMobile);
  const fil = conversation(page, isMobile, /Nadia Haddad/);

  const cartes = fil.locator(".attachment").filter({ hasText: "Position partagée" });
  await expect(cartes).toHaveCount(2);

  // Avec précision : les coordonnées à la française, puis « à 30 m près », l'espace insécable
  // avant l'unité.
  const precise = cartes.nth(0);
  await expect(precise).toContainText("48,8584° N, 2,2945° E · à 30\u00a0m près", { useInnerText: true });
  await expect(precise).not.toContainText("{");

  // Sans précision : les coordonnées seules.
  const lieu = cartes.nth(1);
  await expect(lieu.locator(".attachment-meta")).toHaveText("48,85341° N, 2,3488° E");

  // Le bouton dit où il mène, coordonnées comprises, pour qui ne voit pas l'icône.
  const bouton = precise.getByRole("button", { name: "Voir la position 48,8584° N, 2,2945° E sur OpenStreetMap" });
  await expect(bouton).toBeVisible();
  await expect(
    lieu.getByRole("button", { name: "Voir la position 48,85341° N, 2,3488° E sur OpenStreetMap" }),
  ).toBeVisible();

  // Rien ne part vers OpenStreetMap avant le clic ; au clic, c'est la page du point qui s'ouvre.
  expect(await liensOuverts(page)).toEqual([]);
  await toucher(bouton, isMobile);
  expect(await liensOuverts(page)).toEqual([
    "https://www.openstreetmap.org/?mlat=48.8584&mlon=2.2945#map=16/48.8584/2.2945",
  ]);
});
