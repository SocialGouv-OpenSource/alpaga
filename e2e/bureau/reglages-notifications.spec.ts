// Fenêtre « Notifications » du compte (#988), en mode démo : les trois réglages de
// l'ordinateur, « Me prévenir des messages qui me concernent », « Jouer un son » et « Montrer
// le texte des messages ». Les mots-clés de la même fenêtre ont leur essai (`mots-cles.spec.ts`),
// la pastille de l'icône (`pastille.spec.ts`) et les heures (`heures-notifications.spec.ts`) aussi.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

async function ouvrir(page: Page) {
  await page.getByRole("button", { name: "Mon compte", exact: true }).click();
  await page.getByRole("menuitem", { name: "Notifications", exact: true }).click();
  const fenetre = page.getByRole("dialog", { name: "Notifications", exact: true });
  await expect(fenetre).toBeVisible();
  return fenetre;
}

test("les trois réglages sont cochés au départ ; un choix est gardé quand la fenêtre se rouvre (#988)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  let fenetre = await ouvrir(page);
  await expect(fenetre).toContainText("Sur cet ordinateur");
  const prevenir = () => fenetre.getByRole("checkbox", { name: /^Me prévenir des messages qui me concernent/ });
  const son = () => fenetre.getByRole("checkbox", { name: /^Jouer un son/ });
  const texte = () => fenetre.getByRole("checkbox", { name: /^Montrer le texte des messages/ });
  // Ces trois-là, et les heures choisies, éteintes au départ (#1813).
  await expect(fenetre.getByRole("checkbox")).toHaveCount(4);
  await expect(fenetre.getByRole("checkbox", { name: /^Me prévenir seulement à ces heures/ })).not.toBeChecked();
  await expect(prevenir()).toBeChecked();
  await expect(son()).toBeChecked();
  await expect(texte()).toBeChecked();
  // Ce que chaque case veut dire est écrit à côté d'elle.
  await expect(fenetre).toContainText("Messages privés, mentions et mots-clés, même fenêtre fermée.");
  await expect(fenetre).toContainText("Sinon, seulement leur auteur : utile en réunion ou en partage d’écran.");

  await son().uncheck();
  await texte().uncheck();
  await fenetre.getByRole("button", { name: "Terminé" }).click();
  await expect(fenetre).toBeHidden();

  // Rouverte : la fenêtre relit les réglages enregistrés, pas ceux de départ.
  fenetre = await ouvrir(page);
  await expect(prevenir()).toBeChecked();
  await expect(son()).not.toBeChecked();
  await expect(texte()).not.toBeChecked();
  await texte().check();
  await page.keyboard.press("Escape");
  await expect(fenetre).toBeHidden();
  fenetre = await ouvrir(page);
  await expect(son()).not.toBeChecked();
  await expect(texte()).toBeChecked();
});

test("sans « Me prévenir », le son et le texte ne se règlent plus, et gardent leur valeur (#988)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  let fenetre = await ouvrir(page);
  const prevenir = () => fenetre.getByRole("checkbox", { name: /^Me prévenir des messages qui me concernent/ });
  const son = () => fenetre.getByRole("checkbox", { name: /^Jouer un son/ });
  const texte = () => fenetre.getByRole("checkbox", { name: /^Montrer le texte des messages/ });
  await son().uncheck();
  await prevenir().uncheck();
  await expect(son()).toBeDisabled();
  await expect(texte()).toBeDisabled();
  // Coupées, pas oubliées : chaque case garde ce qu'elle valait.
  await expect(son()).not.toBeChecked();
  await expect(texte()).toBeChecked();

  await fenetre.getByRole("button", { name: "Terminé" }).click();
  fenetre = await ouvrir(page);
  await expect(prevenir()).not.toBeChecked();
  await expect(son()).toBeDisabled();
  await prevenir().check();
  await expect(son()).toBeEnabled();
  await expect(texte()).toBeEnabled();
  await expect(son()).not.toBeChecked();
  await expect(texte()).toBeChecked();
});
