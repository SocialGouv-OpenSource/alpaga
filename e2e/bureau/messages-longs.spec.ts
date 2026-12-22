// Message très long (#789) : replié au-delà d'une vingtaine de lignes, avec « Afficher plus »
// et « Afficher moins », comme dans Mattermost. Un message court ne l'est jamais.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const saisie = (page: Page) => page.getByRole("textbox", { name: /^Message dans / });
const derniereLigne = (page: Page) => page.getByRole("main").locator(".msg[data-id]").last();

async function envoyer(page: Page, texte: string) {
  await saisie(page).fill(texte);
  await saisie(page).press("Enter");
  await expect(derniereLigne(page)).toContainText(texte.split("\n")[0]);
}

test("un message de 40 lignes se replie, et se déplie au clavier (#789)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const lignes = Array.from({ length: 40 }, (_, i) => `Ligne ${i + 1} du compte rendu de la réunion.`);
  await envoyer(page, lignes.join("\n"));
  const plus = derniereLigne(page).getByRole("button", { name: "Afficher plus" });
  await expect(plus).toHaveAttribute("aria-expanded", "false");
  const pli = derniereLigne(page).locator(".msg-fold");
  expect((await pli.boundingBox())?.height).toBeLessThan(440);

  await plus.focus();
  await page.keyboard.press("Enter");
  const moins = derniereLigne(page).getByRole("button", { name: "Afficher moins" });
  await expect(moins).toHaveAttribute("aria-expanded", "true");
  await expect(moins).toBeFocused();
  expect((await pli.boundingBox())?.height).toBeGreaterThan(600);

  await page.keyboard.press("Enter");
  await expect(plus).toBeVisible();
});

test("un message de quelques lignes ne se replie pas (#789)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await envoyer(page, "Première ligne.\nDeuxième ligne.\nTroisième ligne.");
  await expect(derniereLigne(page).getByRole("button", { name: /^Afficher (plus|moins)$/ })).toHaveCount(0);
});
