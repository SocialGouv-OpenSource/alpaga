// Enregistrés et Rappels (#1466, RGAA 12.8) : au clavier, l'entrée choisie mène au message,
// qui prend le focus, comme depuis Mentions, la recherche et les épinglés.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const canaux = (page: Page) => page.getByRole("navigation", { name: "Canaux" });
const message = (page: Page) => page.locator("main .msg[data-id]").filter({ hasText: "séminaire de direction" }).first();
const volet = (page: Page, nom: string) => page.getByRole("complementary", { name: nom });

/** Quitte #général, ouvre le volet au clavier et y choisit la première entrée. */
async function choisir(page: Page, entree: string, nom: string) {
  await canaux(page).getByRole("button", { name: /^café(,|$)/ }).click();
  await expect(page.getByRole("heading", { level: 1, name: /café/ })).toBeVisible();
  await canaux(page).getByRole("button", { name: new RegExp(`^${entree}(,|$)`) }).press("Enter");
  await volet(page, nom).getByRole("listitem").getByRole("button").first().press("Enter");
}

async function rappeler(page: Page) {
  await page.getByRole("menuitem", { name: "Me le rappeler…" }).click();
  await page.getByRole("dialog", { name: "Me le rappeler" }).getByRole("button", { name: "Dans 1 heure" }).click();
}

test("Enregistrés : le message choisi est à l'écran et a le focus", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await message(page).hover();
  await message(page).getByRole("button", { name: "Enregistrer", exact: true }).click();
  await choisir(page, "Enregistrés", "Messages enregistrés");
  await expect(message(page)).toBeFocused();
  await expect(message(page)).toBeInViewport();
});

test("Rappels : le message choisi est à l'écran et a le focus", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await message(page).hover();
  await message(page).getByRole("button", { name: "Plus d’actions" }).click();
  await rappeler(page);
  await choisir(page, "Rappels", "Rappels");
  await expect(message(page)).toBeFocused();
  await expect(message(page)).toBeInViewport();
});

test("une réponse de fil : le fil s'ouvre et la réponse a le focus", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await message(page).getByRole("button", { name: "Répondre dans le fil" }).press("Enter");
  const fil = volet(page, "Fil de discussion");
  await fil.getByRole("textbox", { name: "Répondre dans le fil" }).fill("Je m’inscris.");
  await page.keyboard.press("Enter");
  const reponse = fil.locator(".msg[data-id]").filter({ hasText: "Je m’inscris." });
  await reponse.hover();
  await reponse.getByRole("button", { name: "Enregistrer", exact: true }).click();
  await reponse.getByRole("button", { name: "Plus d’actions" }).click();
  await rappeler(page);

  await choisir(page, "Enregistrés", "Messages enregistrés");
  await expect(reponse).toBeFocused();
  await choisir(page, "Rappels", "Rappels");
  await expect(reponse).toBeFocused();
});
