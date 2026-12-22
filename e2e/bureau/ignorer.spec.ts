// Ignorer une personne (#783), en mode démo : depuis sa fiche, avec une confirmation qui dit
// ce qui change ; puis la liste de « Mon compte », pour revenir en arrière.
import type { Locator, Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const PERSONNE = "Nadia Haddad";
const AUTRE = "Karim Benali";
const fiche = (page: Page) => page.getByRole("dialog", { name: PERSONNE });
const ouvrirFiche = (page: Page) => page.getByRole("main").getByRole("button", { name: PERSONNE, exact: true }).first().click();

/**
 * Active un bouton au clavier, comme le fait qui navigue sans souris. Sur Mac, WebKit ne donne
 * pas le focus à un bouton cliqué : seul le clavier montre où va le focus quand le bouton disparaît.
 */
async function auClavier(page: Page, bouton: Locator) {
  await bouton.focus();
  await page.keyboard.press("Enter");
}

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
  await auClavier(page, liste.getByRole("button", { name: /^Ne plus ignorer / }));
  await expect(liste).toHaveCount(0);
  await expect(compte).toContainText("Vous n’ignorez personne.");
  // La liste est vide : le focus passe à son titre, il ne se perd pas.
  await expect(compte.getByRole("heading", { name: "Personnes ignorées" })).toBeFocused();
});

test("« Ne plus ignorer » ne perd pas le focus : fiche, puis ligne voisine de « Mon compte » (#783)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  const ignorer = async (nom: string) => {
    await page.getByRole("main").getByRole("button", { name: nom, exact: true }).first().click();
    await page.getByRole("dialog", { name: nom }).getByRole("button", { name: "Ignorer cette personne…" }).click();
    await page.getByRole("alertdialog", { name: `Ignorer ${nom} ?` }).getByRole("button", { name: "Ignorer", exact: true }).click();
    await expect(page.locator(".toast")).toContainText(`Vous ignorez maintenant ${nom}.`);
  };

  // Sur la fiche, « Ne plus ignorer » laisse sa place à « Ignorer cette personne… », qui prend le focus.
  await ignorer(PERSONNE);
  await ouvrirFiche(page);
  await auClavier(page, fiche(page).getByRole("button", { name: "Ne plus ignorer" }));
  await expect(page.locator(".toast")).toContainText(`Vous n’ignorez plus ${PERSONNE}.`);
  await expect(fiche(page).getByRole("button", { name: "Ignorer cette personne…" })).toBeFocused();
  await page.keyboard.press("Escape");

  // Dans « Mon compte », la ligne retirée rend le focus au bouton de sa voisine.
  await ignorer(PERSONNE);
  await ignorer(AUTRE);
  const compte = await monCompte(page);
  const liste = compte.getByRole("list", { name: "Personnes ignorées" });
  await expect(liste.getByRole("listitem")).toHaveCount(2);
  const boutons = liste.getByRole("button", { name: /^Ne plus ignorer / });
  const voisine = await boutons.nth(1).getAttribute("aria-label");
  await auClavier(page, boutons.first());
  await expect(liste.getByRole("listitem")).toHaveCount(1);
  await expect(liste.getByRole("button", { name: voisine ?? "", exact: true })).toBeFocused();
});
