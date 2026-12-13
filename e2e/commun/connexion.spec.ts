// Écran de connexion (#137), bureau et téléphone : on y arrive en quittant la démo.

import { expect, ouvrirDemo, quiALeFocus, sansNom, test } from "../outils";

test("écran de connexion : titre, champ nommé, retour à la démo", async ({ page, depart, isMobile, suivant }) => {
  await ouvrirDemo(page, depart);
  if (isMobile) {
    await page.getByRole("navigation", { name: "Sections" }).getByRole("button", { name: /^Compte/ }).tap();
    await page.getByRole("button", { name: "Quitter la démo" }).tap();
  } else {
    await page.getByRole("button", { name: "Mon compte", exact: true }).click();
    await page.getByRole("menuitem", { name: "Quitter la démo" }).click();
  }

  await expect(page.getByRole("heading", { level: 1, name: "Connexion" })).toBeVisible();
  const serveur = page.getByRole("combobox", { name: "Votre serveur Tchap" });
  await expect(serveur).toBeVisible();
  // Dans un navigateur, seule la démo est disponible.
  await expect(page.getByRole("button", { name: "Se connecter" })).toBeDisabled();
  expect(await sansNom(page)).toEqual([]);

  const demo = page.getByRole("button", { name: "Mode démo" });
  if (isMobile) {
    await demo.tap();
  } else {
    // Au clavier : le choix du serveur, puis « Mode démo » (« Se connecter » est désactivé).
    for (let i = 0; i < 6 && !(await serveur.evaluate((s) => s === document.activeElement)); i++) {
      await page.keyboard.press(suivant);
    }
    await expect(serveur, `le focus est sur ${await quiALeFocus(page)}`).toBeFocused();
    await page.keyboard.press(suivant);
    await expect(demo).toBeFocused();
    await page.keyboard.press("Enter");
  }
  await expect(page.getByRole("log", { name: "Messages qui arrivent" })).toBeAttached();
});

test("écran de connexion : titre de la fenêtre et zone principale (#194)", async ({ page, depart, isMobile }) => {
  await ouvrirDemo(page, depart);
  await expect(page).toHaveTitle(isMobile ? "Canaux – Alpaga" : "#général – Alpaga");
  if (isMobile) {
    await page.getByRole("navigation", { name: "Sections" }).getByRole("button", { name: /^Compte/ }).tap();
    await page.getByRole("button", { name: "Quitter la démo" }).tap();
  } else {
    await page.getByRole("button", { name: "Mon compte", exact: true }).click();
    await page.getByRole("menuitem", { name: "Quitter la démo" }).click();
  }
  await expect(page).toHaveTitle("Connexion – Alpaga");
  const main = page.getByRole("main");
  await expect(main).toHaveCount(1);
  await expect(main.getByRole("heading", { level: 1, name: "Connexion" })).toBeVisible();
});
