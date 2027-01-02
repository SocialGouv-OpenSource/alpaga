// Ôter sa réaction ou retirer un signet fait disparaître le bouton qui a le focus : au clavier, il
// passe au voisin, sinon au message ou au nom du canal (#1959). Le téléphone a son essai
// (`e2e/telephone/focus-retrait.spec.ts`).
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const principal = (page: Page) => page.getByRole("main");

async function ouvrirCanal(page: Page, nom: string) {
  await page.getByRole("navigation", { name: "Canaux" }).getByRole("button", { name: new RegExp(`^${nom}(,|$)`) }).click();
  await expect(page.getByRole("heading", { level: 1, name: new RegExp(nom) })).toBeVisible();
}

test("réaction ôtée au clavier : le focus va à la pastille voisine, puis au message (#1959)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await ouvrirCanal(page, "café");
  const saisie = principal(page).getByRole("textbox", { name: /^Message dans / });
  await saisie.fill("Qui vient ?");
  await saisie.press("Enter");
  const message = principal(page).locator(".msg[data-id]").filter({ hasText: "Qui vient ?" });
  const pastille = (emoji: string) => message.getByRole("button", { name: `${emoji} : vous` });
  for (const emoji of ["👍", "❤️"]) {
    await message.getByRole("button", { name: `Réagir ${emoji}` }).focus();
    await page.keyboard.press("Enter");
    await expect(pastille(emoji)).toBeVisible();
  }

  await pastille("👍").focus();
  await page.keyboard.press("Enter");
  await expect(pastille("👍")).toHaveCount(0);
  await expect(pastille("❤️")).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(pastille("❤️")).toHaveCount(0);
  await expect(message).toBeFocused();
});

test("signet retiré au clavier : le focus va au signet voisin, puis au nom du canal (#1959)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await ouvrirCanal(page, "migration-tchap");
  const signets = page.getByRole("group", { name: "Signets du canal" });
  await signets.getByRole("button", { name: "Ajouter un signet" }).click();
  const fenetre = page.getByRole("dialog", { name: "Ajouter un signet" });
  await fenetre.getByRole("textbox", { name: "Lien", exact: true }).fill("https://exemple.test/notes");
  await fenetre.getByRole("textbox", { name: /^Titre/ }).fill("Notes");
  await fenetre.getByRole("button", { name: "Ajouter le signet" }).click();
  await expect(signets.getByRole("button", { name: "Notes", exact: true })).toBeVisible();

  const retirer = async (nom: string) => {
    await signets.getByRole("button", { name: `Retirer « ${nom} » des signets` }).focus();
    await page.keyboard.press("Enter");
    await expect(signets.getByRole("button", { name: nom, exact: true })).toHaveCount(0);
  };
  await retirer("Plan de migration");
  await expect(signets.getByRole("button", { name: "Notes", exact: true })).toBeFocused();
  await retirer("Notes");
  // C'était le dernier : la barre des signets est partie avec lui.
  await expect(signets).toHaveCount(0);
  await expect(page.getByTitle("Gérer le canal")).toBeFocused();
});

test("conversation privée, dernier signet retiré au clavier : le focus va à son titre (#1959)", async ({ page, depart }) => {
  // Son en-tête n'a pas de menu : le nom est un simple titre. La démo laisse y épingler.
  await ouvrirDemo(page, `${depart}${depart.includes("?") ? "&" : "?"}epingler`);
  await ouvrirCanal(page, "Karim Benali");
  const saisie = principal(page).getByRole("textbox", { name: /^Message/ });
  await saisie.fill("Les notes : https://exemple.test/notes");
  await saisie.press("Enter");
  const message = principal(page).locator(".msg[data-id]").filter({ hasText: "Les notes" });
  await message.hover();
  await message.getByRole("button", { name: "Épingler au canal" }).click();
  const signets = page.getByRole("group", { name: "Signets du canal" });
  await signets.getByRole("button", { name: /^Retirer / }).focus();
  await page.keyboard.press("Enter");
  await expect(signets).toHaveCount(0);
  await expect(page.getByRole("heading", { level: 1, name: "Karim Benali" })).toBeFocused();
});
