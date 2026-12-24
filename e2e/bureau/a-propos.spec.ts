// « À propos d'Alpaga » (#988), en mode démo : la version installée, ce qu'est l'app, et les
// deux liens, vers le site et vers la page des versions. La recherche de mise à jour, dans la
// même fenêtre de l'app de bureau, est le ticket #913.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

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

test("« À propos d'Alpaga » donne la version, et mène au site et à la page des versions (#988)", async ({
  page,
  depart,
}) => {
  await retenirLesLiens(page);
  await ouvrirDemo(page, depart);
  const compte = page.getByRole("button", { name: "Mon compte", exact: true });
  await compte.click();
  await page.getByRole("menuitem", { name: "À propos d’Alpaga", exact: true }).click();
  const fenetre = page.getByRole("dialog", { name: "À propos d’Alpaga" });
  await expect(fenetre.getByRole("heading", { level: 2 })).toHaveText("Alpaga");
  // La version, à dire dans un ticket : trois nombres, sans rien d'autre.
  await expect(fenetre.locator(".about-version")).toHaveText(/^Version \d+\.\d+\.\d+$/);
  await expect(fenetre).toContainText("Client de bureau pour Tchap, organisé comme Mattermost");
  await expect(fenetre).toContainText("Application non officielle");

  // Rien n'est ouvert avant un clic.
  expect(await liensOuverts(page)).toEqual([]);
  await fenetre.getByRole("button", { name: "Site d’Alpaga" }).click();
  await fenetre.getByRole("button", { name: "Toutes les versions" }).click();
  expect(await liensOuverts(page)).toEqual([
    "https://socialgouv-opensource.github.io/alpaga-website/",
    "https://github.com/SocialGouv-OpenSource/alpaga/releases",
  ]);
  // Les liens laissent la fenêtre ouverte ; « Fermer » la ferme.
  await expect(fenetre).toBeVisible();
  await fenetre.getByRole("button", { name: "Fermer", exact: true }).click();
  await expect(fenetre).toBeHidden();
});
