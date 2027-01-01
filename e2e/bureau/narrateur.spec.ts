// Sous Windows, un champ qui désigne un résultat de sa liste (`aria-activedescendant`) cesse d'être
// l'élément actif : le Narrateur reprend les touches, et la suite du mot est perdue (#1744). Les
// trois champs à liste y restent donc de simples champs de texte, et le résultat choisi est dit
// par la région d'annonce. Le Narrateur lui-même ne se joue pas ici : la recette le demande.
import type { Locator, Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const saisie = (page: Page) => page.getByRole("textbox", { name: "Message dans #général" });
const annonce = (page: Page) => page.locator('.live-region[role="status"]');

/** Le champ, jamais une liste déroulante, ne désigne rien : ni à l'ouverture, ni après une touche. */
async function champSimple(champ: Locator) {
  await expect(champ).toBeFocused();
  for (const attribut of ["role", "aria-activedescendant", "aria-expanded", "aria-controls"])
    await expect(champ).not.toHaveAttribute(attribut, /.*/);
}

test.beforeEach(async ({ page, depart }) => {
  await page.addInitScript(() => Object.defineProperty(Navigator.prototype, "platform", { get: () => "Win32" }));
  await ouvrirDemo(page, depart);
});

test("« Aller à… » : le mot s'écrit en entier, le résultat choisi se dit avec son rang", async ({ page }) => {
  await saisie(page).focus();
  await page.keyboard.press("Control+k");
  const fenetre = page.getByRole("dialog", { name: "Aller à ou rechercher" });
  const champ = fenetre.getByRole("textbox", { name: "Aller à ou rechercher" });
  await champSimple(champ);
  // Rien ne se dit avant une touche : seul le champ est lu.
  await expect(annonce(page)).toHaveText("");

  await page.keyboard.type("general");
  await expect(champ).toHaveValue("general");
  await expect(annonce(page)).toHaveText(/^#général, .*1 sur \d+$/);
  await champSimple(champ);

  await page.keyboard.press("ArrowDown");
  await expect(fenetre.locator("#switch-1")).toHaveAttribute("aria-selected", "true");
  await expect(annonce(page)).toHaveText(/, 2 sur \d+$/);
  await champSimple(champ);

  await page.keyboard.press("Escape");
  await expect(fenetre).toBeHidden();
  await expect(saisie(page)).toBeFocused();
});

test("« Transférer » : la destination choisie se dit, Entrée transfère", async ({ page }) => {
  const message = page.getByRole("main").locator(".msg[data-id]").last();
  await message.hover();
  await message.getByRole("button", { name: "Plus d’actions" }).click();
  await page.getByRole("menuitem", { name: "Transférer…" }).click();
  const champ = page.getByRole("textbox", { name: "Transférer vers" });
  await champSimple(champ);
  await page.keyboard.type("cafe");
  await expect(annonce(page)).toHaveText(/^#café, .+, 1 sur 1$/);
  await champSimple(champ);
  await page.keyboard.press("Enter");
  await expect(page.locator(".toast")).toHaveText("Message transféré dans #café.");
});

test("« Emoji » : l'emoji choisi se dit, et le nombre trouvé n'est pas dit deux fois", async ({ page }) => {
  await page.getByRole("button", { name: "Insérer un emoji" }).click();
  const selecteur = page.getByRole("dialog", { name: "Emoji" });
  const champ = selecteur.getByRole("textbox", { name: "Rechercher un emoji" });
  await expect(selecteur.getByRole("option").first()).toBeVisible();
  await champSimple(champ);
  await expect(annonce(page)).toHaveText("");

  await page.keyboard.type("coeur");
  await expect(champ).toHaveValue("coeur");
  await expect(annonce(page)).toHaveText(/cœur.*, 1 sur \d+$/);
  await expect(selecteur.getByRole("status")).toHaveText("");
  await page.keyboard.press("ArrowRight");
  await expect(annonce(page)).toHaveText(/, 2 sur \d+$/);
  await champSimple(champ);

  // Rien de trouvé : c'est le nombre qui se dit.
  await champ.fill("zzzzqq");
  await expect(selecteur.getByRole("status")).toHaveText(/^0 /);
});
