// Sous Windows, un champ qui désigne un résultat de sa liste (`aria-activedescendant`) cesse d'être
// l'élément actif : le Narrateur reprend les touches, et la suite du mot est perdue (#1744). Les
// trois champs à liste y restent donc de simples champs de texte, et le résultat choisi est dit
// par la région d'annonce. Le Narrateur lui-même ne se joue pas ici : la recette le demande.
import type { Locator, Page } from "@playwright/test";
import { expect, guetter, ouvrirDemo, test } from "../outils";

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

test("« Emoji » : à chaque ouverture, le champ a le focus bien avant que la grille soit donnée au lecteur d'écran", async ({ page }) => {
  // Dès la deuxième ouverture, champ et grille arrivaient ensemble, et le Narrateur restait en mode
  // balayage. L'écart seul compte : une machine lente ne fait que l'allonger.
  await page.evaluate(() => {
    const ecarts: number[] = [];
    Object.assign(window, { ecarts });
    let focus: number | null = null;
    document.addEventListener("focusin", (e) => {
      if ((e.target as Element).closest(".emoji-search")) focus = performance.now();
    });
    // La grille est donnée quand elle arrive sans `aria-hidden`, ou quand elle le perd.
    new MutationObserver(() => {
      if (focus === null || !document.querySelector(".emoji-grid:not([aria-hidden])")) return;
      ecarts.push(performance.now() - focus);
      focus = null;
    }).observe(document.body, { childList: true, subtree: true, attributes: true, attributeFilter: ["aria-hidden"] });
  });
  const selecteur = page.getByRole("dialog", { name: "Emoji" });
  for (let ouverture = 0; ouverture < 3; ouverture++) {
    await page.getByRole("button", { name: "Insérer un emoji" }).click();
    // `option` ne trouve les emojis qu'une fois donnés au lecteur d'écran.
    await expect(selecteur.getByRole("option").first()).toBeVisible();
    await page.keyboard.type("coeur");
    await expect(selecteur.getByRole("textbox")).toHaveValue("coeur");
    await page.keyboard.press("Escape");
    await expect(saisie(page)).toBeFocused();
  }
  const ecarts = await page.evaluate(() => (window as unknown as { ecarts: number[] }).ecarts);
  expect(ecarts).toHaveLength(3);
  // La minuterie du navigateur s'arrondit d'une milliseconde ou deux.
  for (const ecart of ecarts) expect(ecart).toBeGreaterThan(990);
});

test("« Aller à… » : le lecteur d'écran porte le focus sur un résultat ; il devient choisi, et Alpaga ne le répète pas", async ({ page }) => {
  await saisie(page).focus();
  await page.keyboard.press("Control+k");
  const fenetre = page.getByRole("dialog", { name: "Aller à ou rechercher" });
  await page.keyboard.type("e");
  await expect(annonce(page)).toHaveText(/, 1 sur \d+$/);
  const annonces = await guetter(page.locator(".live-region"), ".sr-only");
  const deuxieme = fenetre.locator("#switch-1");
  await deuxieme.focus();
  await expect(deuxieme).toHaveAttribute("aria-selected", "true");
  // Retour au champ, puis ↓ : le troisième se dit. Le deuxième, lui, ne s'est jamais dit.
  await page.waitForTimeout(600);
  await fenetre.getByRole("textbox", { name: "Aller à ou rechercher" }).focus();
  await page.keyboard.press("ArrowDown");
  await expect(annonce(page)).toHaveText(/, 3 sur \d+$/);
  expect((await annonces()).filter((phrase) => / 2 sur \d+$/.test(phrase))).toEqual([]);
});
