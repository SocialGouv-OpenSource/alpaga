// « Ouvrir Alpaga à l'ouverture de session » (#778), dans « Apparence » : la case passe par le
// contrat `Backend` (#895), la démo a donc la sienne. Décochée au départ, son état est relu à
// chaque ouverture de la fenêtre. Avec `?refus-ouverture-session`, la démo refuse comme un
// système qui ne veut pas : l'erreur s'affiche et la case revient en arrière.
// Le lancement réel à l'ouverture de session reste en recette.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

async function apparence(page: Page) {
  await page.getByRole("button", { name: "Mon compte", exact: true }).click();
  await page.getByRole("menuitem", { name: "Apparence" }).click();
  const fenetre = page.getByRole("dialog", { name: "Apparence" });
  await expect(fenetre).toBeVisible();
  return fenetre;
}

const CASE = /^Ouvrir Alpaga à l’ouverture de session/;

test("la case est décochée au départ, et son état est relu à chaque ouverture", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  let fenetre = await apparence(page);
  const laCase = () => fenetre.getByRole("checkbox", { name: CASE });
  await expect(laCase()).toBeEnabled();
  await expect(laCase()).not.toBeChecked();

  await laCase().check();
  await expect(fenetre.getByRole("alert")).toHaveCount(0);
  await fenetre.getByRole("button", { name: "Terminé" }).click();
  await expect(fenetre).toHaveCount(0);

  // Rouverte, la fenêtre relit l'état enregistré : la case est restée cochée.
  fenetre = await apparence(page);
  await expect(laCase()).toBeChecked();
  await laCase().uncheck();
  await page.keyboard.press("Escape");
  await expect(fenetre).toHaveCount(0);

  fenetre = await apparence(page);
  await expect(laCase()).toBeEnabled();
  await expect(laCase()).not.toBeChecked();
});

test("le système refuse : l'erreur s'affiche et la case revient en arrière", async ({ page, depart }) => {
  await ouvrirDemo(page, `${depart}${depart.includes("?") ? "&" : "?"}refus-ouverture-session`);
  let fenetre = await apparence(page);
  const laCase = () => fenetre.getByRole("checkbox", { name: CASE });
  await expect(laCase()).toBeEnabled();

  await laCase().click();
  await expect(fenetre.getByRole("alert")).toHaveText("Réglage non enregistré : le système a refusé.");
  await expect(laCase()).not.toBeChecked();

  // Rien n'a été enregistré : la fenêtre rouverte montre la case décochée, sans erreur.
  await page.keyboard.press("Escape");
  fenetre = await apparence(page);
  await expect(laCase()).toBeEnabled();
  await expect(laCase()).not.toBeChecked();
  await expect(fenetre.getByRole("alert")).toHaveCount(0);
});
