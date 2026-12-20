// Raccourcis de Mattermost (#740), un essai chacun, en mode démo. ⌘ sur Mac, Ctrl ailleurs ;
// pour Précédent et Suivant, ⌘[ et ⌘] sur Mac, Alt ← et Alt → ailleurs.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const MAC = process.platform === "darwin";
const canaux = (page: Page) => page.getByRole("navigation", { name: "Canaux" });
const titre = (page: Page) => page.getByRole("heading", { level: 1 });
const derniereLigne = (page: Page) => page.getByRole("main").locator(".msg[data-id]").last();
const saisie = (page: Page) => page.getByRole("textbox", { name: /^Message dans / });
const fil = (page: Page) => page.getByRole("complementary", { name: "Fil de discussion" });

test("Maj ↑ dans la zone de saisie vide : répondre dans le fil du dernier message (#740)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await saisie(page).focus();
  await page.keyboard.press("Shift+ArrowUp");
  const reponse = fil(page).getByRole("textbox", { name: "Répondre dans le fil" });
  await expect(reponse).toBeFocused();
  await page.keyboard.type("Réponse au dernier message.");
  await page.keyboard.press("Enter");
  await expect(fil(page)).toContainText("Réponse au dernier message.");
  // C'est bien le fil du dernier message du canal.
  await expect(derniereLigne(page).getByRole("button", { name: /^\d+ réponses?/ })).toBeVisible();
});

test("⌘[ et ⌘] : le canal ouvert avant, puis celui d'après (#740)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const premier = (await titre(page).textContent()) ?? "";
  await canaux(page).getByRole("button", { name: "café", exact: true }).click();
  await expect(titre(page)).toHaveText(/café/);
  await page.keyboard.press(MAC ? "Meta+BracketLeft" : "Alt+ArrowLeft");
  await expect(titre(page)).toHaveText(premier);
  await page.keyboard.press(MAC ? "Meta+BracketRight" : "Alt+ArrowRight");
  await expect(titre(page)).toHaveText(/café/);
});

test("⌘. ferme le panneau de droite, puis le rouvre (#740)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await derniereLigne(page).getByRole("button", { name: "Répondre dans le fil" }).focus();
  await page.keyboard.press("Enter");
  await expect(fil(page)).toBeVisible();
  await page.keyboard.press("ControlOrMeta+.");
  await expect(fil(page)).toBeHidden();
  await page.keyboard.press("ControlOrMeta+.");
  await expect(fil(page)).toBeVisible();
});

test("⌘⇧L revient à la zone de saisie (#740)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await canaux(page).getByRole("button", { name: "café", exact: true }).focus();
  await expect(saisie(page)).not.toBeFocused();
  await page.keyboard.press("ControlOrMeta+Shift+KeyL");
  await expect(saisie(page)).toBeFocused();
});

test("« +:+1: » envoyé seul réagit au dernier message, sans l'envoyer (#740)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const dernier = derniereLigne(page);
  const avant = await page.getByRole("main").locator(".msg[data-id]").count();
  await saisie(page).focus();
  await page.keyboard.type("+:+1:");
  await page.keyboard.press("Enter");
  await expect(dernier.getByRole("button", { name: /^👍.*vous/ })).toBeVisible();
  await expect(saisie(page)).toHaveValue("");
  await expect(page.getByRole("main").locator(".msg[data-id]")).toHaveCount(avant);
});
