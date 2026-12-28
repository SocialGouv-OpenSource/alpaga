// « Paramètres du canal » (#941) : son nom et sa description, que ses administrateurs
// peuvent changer. L'en-tête et la liste des canaux suivent aussitôt.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const canaux = (page: Page) => page.getByRole("navigation", { name: "Canaux" });

async function ouvrirParametres(page: Page) {
  await page.getByTitle("Gérer le canal").click();
  await page.getByRole("menuitem", { name: "Paramètres du canal" }).click();
  const fenetre = page.getByRole("dialog", { name: "Paramètres du canal" });
  // Les réglages arrivent du moteur : le nom est rempli une fois lus.
  await expect(fenetre.getByRole("textbox", { name: "Nom", exact: true })).not.toHaveValue("");
  return fenetre;
}

test("changer le nom et la description : l'en-tête et la liste suivent (#941)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const fenetre = await ouvrirParametres(page);
  const nom = fenetre.getByRole("textbox", { name: "Nom", exact: true });
  const description = fenetre.getByRole("textbox", { name: /^Description/ });
  const enregistrer = fenetre.getByRole("button", { name: "Enregistrer" });
  await expect(nom).toHaveValue("général");
  await expect(description).toHaveValue("Informations de la direction");
  // Rien de changé : rien à enregistrer.
  await expect(enregistrer).toBeDisabled();
  // Un nom vide ne s'enregistre pas.
  await nom.fill("");
  await expect(enregistrer).toBeDisabled();

  await nom.fill("vie-de-la-direction");
  await description.fill("Informations et rendez-vous de la direction");
  await enregistrer.click();
  await expect(fenetre).toBeHidden();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText(/vie-de-la-direction/);
  await expect(page.getByRole("main").locator("header")).toContainText("Informations et rendez-vous de la direction");
  await expect(canaux(page).getByRole("button", { name: /^vie-de-la-direction(,|$)/ })).toBeVisible();
  await expect(canaux(page).getByRole("button", { name: /^général(,|$)/ })).toHaveCount(0);

  // Rouverte, la fenêtre montre les nouveaux réglages.
  const rouverte = await ouvrirParametres(page);
  await expect(rouverte.getByRole("textbox", { name: "Nom", exact: true })).toHaveValue("vie-de-la-direction");
  await expect(rouverte.getByRole("textbox", { name: /^Description/ })).toHaveValue(
    "Informations et rendez-vous de la direction",
  );
});

test("« Annuler » ne change rien ; une description vidée rend « Aucun objet défini » (#941)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  let fenetre = await ouvrirParametres(page);
  await fenetre.getByRole("textbox", { name: "Nom", exact: true }).fill("renommé-puis-annulé");
  await fenetre.getByRole("button", { name: "Annuler" }).click();
  await expect(fenetre).toBeHidden();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText(/général/);

  fenetre = await ouvrirParametres(page);
  await expect(fenetre.getByRole("textbox", { name: "Nom", exact: true })).toHaveValue("général");
  await fenetre.getByRole("textbox", { name: /^Description/ }).fill("");
  await fenetre.getByRole("button", { name: "Enregistrer" }).click();
  await expect(fenetre).toBeHidden();
  await expect(page.getByRole("main").locator("header")).toContainText("Aucun objet défini");
});

test("simple membre du canal : les champs sont en lecture seule, et la raison est dite (#941)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await canaux(page).getByRole("button", { name: /^annonces(,|$)/ }).click();
  await expect(page.getByRole("heading", { level: 1, name: /annonces/ })).toBeVisible();
  const fenetre = await ouvrirParametres(page);
  await expect(fenetre).toContainText("Seuls les administrateurs du canal peuvent changer son nom et sa description.");
  await expect(fenetre.getByRole("textbox", { name: "Nom", exact: true })).not.toBeEditable();
  await expect(fenetre.getByRole("textbox", { name: /^Description/ })).not.toBeEditable();
  await expect(fenetre.getByRole("button", { name: "Enregistrer" })).toBeDisabled();
});
