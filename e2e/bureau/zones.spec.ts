// F6 et Maj F6 (#1921) : d'une zone de la fenêtre à l'autre, dans les deux sens. Chaque zone
// reprend le focus là où il était, sinon à son élément courant. Une fenêtre ouverte le garde.
import type { Page } from "@playwright/test";
import { expect, focusDans, ouvrirDemo, test } from "../outils";

const equipes = (page: Page) => page.getByRole("navigation", { name: "Équipes" });
const canaux = (page: Page) => page.getByRole("navigation", { name: "Canaux" });
const canal = (page: Page, nom: string) => canaux(page).getByRole("button", { name: new RegExp(`^${nom}(,|$)`) });
const saisie = (page: Page) => page.getByRole("main").getByRole("textbox", { name: /^Message dans / });
const dernierMessage = (page: Page) => page.getByRole("main").locator(".msg[data-id]").last();
const equipe = (page: Page) => equipes(page).locator('[aria-pressed="true"]');

test.beforeEach(async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await expect(saisie(page)).toBeFocused();
});

test("F6 et Maj F6 font le tour des zones, chacune à son élément courant (#1921)", async ({ page }) => {
  // Sans panneau de droite : après la zone de saisie viennent les équipes.
  for (const zone of [equipe(page), canal(page, "général"), dernierMessage(page), saisie(page), equipe(page)]) {
    await page.keyboard.press("F6");
    await expect(zone).toBeFocused();
  }
  for (const zone of [saisie(page), dernierMessage(page), canal(page, "général"), equipe(page)]) {
    await page.keyboard.press("Shift+F6");
    await expect(zone).toBeFocused();
  }
});

test("le panneau de droite compte quand il est ouvert ; une zone reprend là où l'on était (#1921)", async ({ page }) => {
  await canaux(page).getByRole("button", { name: "Enregistrés" }).click();
  const panneau = page.getByRole("complementary");
  await expect.poll(() => focusDans(panneau)).toBe(true);
  await page.keyboard.press("Shift+F6");
  await expect(saisie(page)).toBeFocused();
  await page.keyboard.press("F6");
  await expect.poll(() => focusDans(panneau)).toBe(true);
  await page.keyboard.press("F6");
  await expect(equipe(page)).toBeFocused();

  // La rangée où l'on s'est arrêté, et le message choisi.
  await page.keyboard.press("F6");
  await page.keyboard.press("End");
  const rangee = canaux(page).locator(".side-scroll [data-stop]").last();
  await expect(rangee).toBeFocused();
  await page.keyboard.press("F6");
  await page.keyboard.press("Home");
  const premier = page.getByRole("main").locator(".msg[data-id]").first();
  await expect(premier).toBeFocused();
  await page.keyboard.press("Shift+F6");
  await expect(rangee).toBeFocused();
  await page.keyboard.press("F6");
  await expect(premier).toBeFocused();
});

test("depuis l'en-tête, F6 va aux messages et Maj F6 aux canaux ; une fenêtre ou un menu garde le focus (#1921)", async ({
  page,
}) => {
  const titre = page.getByRole("main").locator("header button").first();
  await titre.focus();
  await page.keyboard.press("F6");
  await expect(dernierMessage(page)).toBeFocused();
  await titre.focus();
  await page.keyboard.press("Shift+F6");
  await expect(canal(page, "général")).toBeFocused();

  await canaux(page).getByRole("button", { name: "Parcourir les canaux", exact: true }).click();
  const fenetre = page.getByRole("dialog", { name: "Parcourir les canaux" });
  await expect.poll(() => focusDans(fenetre)).toBe(true);
  await page.keyboard.press("F6");
  expect(await focusDans(fenetre)).toBe(true);
  await page.keyboard.press("Escape");
  await expect(fenetre).toBeHidden();

  await canaux(page).getByRole("button", { name: "Options de café" }).focus();
  await page.keyboard.press("Enter");
  const menu = page.getByRole("menu");
  await expect.poll(() => focusDans(menu)).toBe(true);
  await page.keyboard.press("F6");
  expect(await focusDans(menu)).toBe(true);
});

test("dans une vue sans messages, le milieu reste une zone (#1921)", async ({ page }) => {
  await canaux(page).getByRole("button", { name: /^Fils de discussion/ }).click();
  const milieu = page.getByRole("main", { name: "Fils de discussion" });
  await expect(milieu).toBeVisible();
  await canal(page, "café").focus();
  await page.keyboard.press("F6");
  await expect.poll(() => focusDans(milieu)).toBe(true);
  await page.keyboard.press("F6");
  await expect.poll(() => focusDans(milieu)).toBe(false);
});
