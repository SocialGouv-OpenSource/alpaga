// « Me prévenir seulement à ces heures » (#1813), en mode démo : le réglage éteint au départ, les
// jours et les heures, et ce que le menu du compte dit du silence, avec « Ne pas déranger » en
// plus. Que la bannière se taise est au moteur, et à la recette.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const compte = (page: Page) => page.getByRole("button", { name: /^Mon compte/ });
const fenetre = (page: Page) => page.getByRole("dialog", { name: "Notifications" });
const reglage = (page: Page) => fenetre(page).getByRole("checkbox", { name: /^Me prévenir seulement à ces heures/ });

async function ouvrirNotifications(page: Page) {
  await compte(page).click();
  await page.getByRole("menuitem", { name: "Notifications", exact: true }).click();
  await expect(reglage(page)).toBeVisible();
}

test("les heures choisies : le compte dit quand les notifications reprennent (#1813)", async ({ page, depart }) => {
  // Lundi 4 janvier 2027, 20 h ; les minuteries courent normalement.
  await page.clock.setFixedTime(new Date(2027, 0, 4, 20));
  await ouvrirDemo(page, depart);
  await expect(compte(page)).toHaveAccessibleName("Mon compte");
  await ouvrirNotifications(page);
  await expect(reglage(page)).not.toBeChecked();
  await expect(fenetre(page).getByLabel("De", { exact: true })).toHaveCount(0);
  await reglage(page).check();
  await expect(fenetre(page).getByLabel("De", { exact: true })).toHaveValue("09:00");
  await expect(fenetre(page).getByLabel("À", { exact: true })).toHaveValue("18:00");
  await expect(compte(page)).toHaveAccessibleName("Mon compte, hors de vos heures, pas de notification jusqu’à demain 09:00");
  await expect(compte(page).locator(".rail-me-quiet")).toBeVisible();

  // Sans le mardi, la reprise est mercredi ; jusqu'à 21 h, on est dans ses heures.
  const mardi = fenetre(page).getByRole("group", { name: "Jours" }).getByRole("checkbox", { name: "mardi" });
  await mardi.uncheck();
  await expect(compte(page)).toHaveAccessibleName(/jusqu’au 6 janvier à 09:00$/);
  await fenetre(page).getByLabel("À", { exact: true }).fill("21:00");
  await expect(compte(page)).toHaveAccessibleName("Mon compte");

  // Gardé à la réouverture de la fenêtre.
  await fenetre(page).getByRole("button", { name: "Terminé" }).click();
  await ouvrirNotifications(page);
  await expect(reglage(page)).toBeChecked();
  await expect(mardi).not.toBeChecked();
  // Une fin avant le début est celle du lendemain.
  await fenetre(page).getByLabel("À", { exact: true }).fill("06:00");
  await expect(fenetre(page).getByText("le lendemain")).toBeVisible();

  // Notifications coupées : rien ne reprendra, le compte n'annonce plus d'heure.
  await fenetre(page).getByLabel("À", { exact: true }).fill("18:00");
  await expect(compte(page)).toHaveAccessibleName(/jusqu’au 6 janvier à 09:00$/);
  await fenetre(page).getByRole("checkbox", { name: /^Me prévenir des messages qui me concernent/ }).uncheck();
  await expect(compte(page)).toHaveAccessibleName("Mon compte");
});

test("« Ne pas déranger » s'ajoute aux heures choisies, et s'arrête à part (#1813)", async ({ page, depart }) => {
  await page.clock.setFixedTime(new Date(2027, 0, 4, 17, 30));
  await ouvrirDemo(page, depart);
  await ouvrirNotifications(page);
  await reglage(page).check();
  await fenetre(page).getByRole("button", { name: "Terminé" }).click();
  await expect(compte(page)).toHaveAccessibleName("Mon compte");

  await compte(page).click();
  await page.getByRole("menuitem", { name: "Ne pas déranger…" }).click();
  await page.getByRole("dialog", { name: "Ne pas déranger" }).getByRole("button", { name: "1 heure" }).click();
  // Une heure mène à 18 h 30, après la fin de la plage : la reprise est le lendemain.
  await expect(compte(page)).toHaveAccessibleName("Mon compte, ne pas déranger jusqu’à demain 09:00");
  await compte(page).click();
  await page.getByRole("menuitem", { name: "Arrêter « Ne pas déranger »" }).click();
  await expect(compte(page)).toHaveAccessibleName("Mon compte");
});
