// Ignorer une personne (#783), en mode démo : depuis sa fiche, avec une confirmation qui dit
// ce qui change ; puis la liste de « Mon compte », pour revenir en arrière.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const PERSONNE = "Nadia Haddad";
const fiche = (page: Page) => page.getByRole("dialog", { name: PERSONNE });
const ouvrirFiche = (page: Page) => page.getByRole("main").getByRole("button", { name: PERSONNE, exact: true }).first().click();

async function monCompte(page: Page) {
  await page.getByRole("button", { name: "Mon compte", exact: true }).click();
  await page.getByRole("menuitem", { name: "Mon compte", exact: true }).click();
  return page.getByRole("dialog", { name: "Mon compte" });
}

test("ignorer une personne depuis sa fiche, puis ne plus l'ignorer depuis « Mon compte » (#783)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await ouvrirFiche(page);
  await fiche(page).getByRole("button", { name: "Ignorer cette personne…" }).click();

  // La confirmation dit ce qui change ; « Annuler » a le focus.
  const confirmation = page.getByRole("alertdialog", { name: `Ignorer ${PERSONNE} ?` });
  await expect(confirmation).toContainText("Vous ne verrez plus ses messages ni ses invitations");
  await expect(confirmation.getByRole("button", { name: "Annuler" })).toBeFocused();
  await confirmation.getByRole("button", { name: "Ignorer", exact: true }).click();
  await expect(confirmation).toBeHidden();
  await expect(page.locator(".toast")).toContainText(`Vous ignorez maintenant ${PERSONNE}.`);

  // Sa fiche le dit, et propose de revenir en arrière.
  await ouvrirFiche(page);
  await expect(fiche(page)).toContainText("Vous ignorez cette personne.");
  await expect(fiche(page).getByRole("button", { name: "Ne plus ignorer" })).toBeVisible();
  await page.keyboard.press("Escape");

  // « Mon compte » la liste ; « Ne plus ignorer » l'en retire.
  const compte = await monCompte(page);
  const liste = compte.getByRole("list", { name: "Personnes ignorées" });
  await expect(liste.getByRole("listitem")).toHaveCount(1);
  await liste.getByRole("button", { name: /^Ne plus ignorer / }).click();
  await expect(liste).toHaveCount(0);
  await expect(compte).toContainText("Vous n’ignorez personne.");
});
