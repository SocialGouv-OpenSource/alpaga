// Un message fait seulement d'un à trois emojis s'affiche en grand (#791), comme dans
// Mattermost et Element ; avec du texte autour, il garde la taille du texte.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const saisie = (page: Page) => page.getByRole("textbox", { name: /^Message dans / });
const derniereLigne = (page: Page) => page.getByRole("main").locator(".msg[data-id]").last();
const taille = (page: Page, selecteur: string) =>
  derniereLigne(page)
    .locator(selecteur)
    .first()
    .evaluate((el) => parseFloat(getComputedStyle(el).fontSize));

async function envoyer(page: Page, texte: string) {
  await saisie(page).focus();
  await page.keyboard.insertText(texte);
  await page.keyboard.press("Enter");
  await expect(derniereLigne(page)).toContainText(texte.trim());
}

test("un à trois emojis seuls : en grand (#791)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await envoyer(page, "🎉 👍");
  await expect(derniereLigne(page).locator(".msg-jumbo")).toBeVisible();
  const texte = await taille(page, ".msg-name");
  expect(await taille(page, ".msg-jumbo")).toBeGreaterThanOrEqual(texte * 1.8);
});

test("des emojis avec du texte : à la taille du texte (#791)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await envoyer(page, "Bravo 🎉");
  await expect(derniereLigne(page).locator(".md")).toBeVisible();
  await expect(derniereLigne(page).locator(".msg-jumbo")).toHaveCount(0);
});
