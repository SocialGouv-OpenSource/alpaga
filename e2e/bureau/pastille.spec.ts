// Pastille de l'icône (#358, proposition 4) : un réglage dans « Notifications », sur
// l'ordinateur. Par défaut, elle compte tous les non-lus ; on peut la limiter aux mentions
// et aux messages privés. Le choix est enregistré aussitôt.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

async function ouvrirNotifications(page: Page) {
  await page.getByRole("button", { name: "Mon compte", exact: true }).click();
  await page.getByRole("menuitem", { name: "Notifications", exact: true }).click();
  const fenetre = page.getByRole("dialog", { name: "Notifications" });
  await expect(fenetre).toBeVisible();
  return fenetre;
}

test("la pastille compte tous les non-lus par défaut ; l'autre choix est retenu", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  let fenetre = await ouvrirNotifications(page);
  const groupe = fenetre.getByRole("group", { name: "Pastille de l’icône d’Alpaga" });
  const tous = groupe.getByRole("radio", { name: /^Tous les messages non lus/ });
  const mentions = groupe.getByRole("radio", { name: /^Mentions et messages privés seulement/ });
  await expect(tous).toBeChecked();
  await expect(mentions).not.toBeChecked();
  await mentions.check();
  await expect(mentions).toBeChecked();
  await expect(tous).not.toBeChecked();
  // Fenêtre fermée puis rouverte : le choix est enregistré.
  await page.keyboard.press("Escape");
  await expect(fenetre).toBeHidden();
  fenetre = await ouvrirNotifications(page);
  await expect(fenetre.getByRole("radio", { name: /^Mentions et messages privés seulement/ })).toBeChecked();
});
