// Aller à une date (#968), comme `/jumptodate` dans Element, en mode démo : le jour au-dessus
// des messages ouvre le choix d'une date, et /date fait de même au clavier. Le canal va au
// premier message du jour choisi. La démo n'a que des messages d'aujourd'hui : « Hier » et
// une date passée mènent donc au premier d'aujourd'hui, le jour suivant qui en a.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const saisie = (page: Page) => page.getByRole("textbox", { name: /^Message dans / });
const premier = (page: Page) => page.getByRole("main").locator(".msg[data-event-id]").first();

test("le jour au-dessus des messages ouvre le choix d'une date (#968)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  // Le jour reste un séparateur ; un clic dessus ouvre le choix.
  const jour = page.getByRole("main").getByRole("separator").filter({ hasText: /^Aujourd/ }).first();
  await expect(jour).toHaveAttribute("title", "Aller à une date");
  await jour.locator("span").click();

  const fenetre = page.getByRole("dialog", { name: "Aller à une date" });
  await expect(fenetre.getByRole("group", { name: "Quel jour" }).getByRole("button")).toHaveText([
    "Aujourd’hui",
    "Hier",
    "Il y a une semaine",
    "Il y a un mois",
  ]);
  await expect(fenetre.getByRole("button", { name: "Aujourd’hui" })).toBeFocused();
  await fenetre.getByRole("button", { name: "Hier" }).click();
  await expect(fenetre).toBeHidden();
  // Le premier message du jour est en vue, et le focus y est (RGAA 12.8).
  await expect(premier(page)).toBeInViewport();
  await expect(premier(page)).toBeFocused();
});

test("/date : « hier » va au premier message, une date incomprise est dite (#968)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await saisie(page).fill("/date 31/02/2026");
  await saisie(page).press("Enter");
  await expect(page.locator(".toast")).toContainText("Date incomprise");
  // Rien n'est parti : la commande reste dans la zone de saisie, à corriger.
  await expect(saisie(page)).toHaveValue("/date 31/02/2026");

  await saisie(page).fill("/date hier");
  await saisie(page).press("Enter");
  await expect(saisie(page)).toHaveValue("");
  await expect(premier(page)).toBeFocused();

  // Sans date : le choix s'ouvre. L'espace ferme la liste des commandes, où Entrée choisirait.
  await saisie(page).fill("/date ");
  await saisie(page).press("Enter");
  await expect(page.getByRole("dialog", { name: "Aller à une date" })).toBeVisible();
});

test("une date à venir est refusée avec sa raison, au bouton comme avec Entrée (#1985)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await saisie(page).fill("/date ");
  await saisie(page).press("Enter");
  const fenetre = page.getByRole("dialog", { name: "Aller à une date" });
  const champ = fenetre.getByLabel("Une autre date");
  const refus = fenetre.getByRole("alert");
  await champ.fill("2096-01-02");
  await champ.press("Enter");
  await expect(refus).toHaveText("Choisissez la date d’aujourd’hui ou une date passée.");
  await expect(champ).toHaveAccessibleDescription("Choisissez la date d’aujourd’hui ou une date passée.");

  // Un champ corrigé n'est plus en faute ; vidé, il l'est au bouton.
  await champ.fill("");
  await expect(refus).toHaveCount(0);
  await fenetre.getByRole("button", { name: "Y aller" }).press("Enter");
  await expect(refus).toBeVisible();

  await champ.fill("2020-01-02");
  await champ.press("Enter");
  await expect(fenetre).toBeHidden();
  await expect(premier(page)).toBeFocused();
});
