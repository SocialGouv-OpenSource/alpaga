// Liste des canaux au clavier (#1920) : un seul arrêt de Tab pour toutes ses rangées, plus les
// boutons de la rangée choisie ; ↑ ↓ Début Fin d'une rangée à l'autre, titres de section compris.
// En démo, « Migration Mattermost » est une section personnelle.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const canaux = (page: Page) => page.getByRole("navigation", { name: "Canaux" });
const bouton = (page: Page, nom: string) => canaux(page).getByRole("button", { name: nom, exact: true });
const rangees = (page: Page) => canaux(page).locator(".side-scroll [data-stop]");
const saisie = (page: Page) => page.getByRole("textbox", { name: /^Message dans / });

test.beforeEach(async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await expect(saisie(page)).toBeFocused();
});

test("un arrêt pour les rangées, le canal ouvert, puis ses options, dans les deux sens (#1920)", async ({
  page,
  suivant,
  precedent,
}) => {
  expect(await rangees(page).count()).toBeGreaterThan(20);
  // À rebours, depuis ce qui suit la liste, puis dans l'ordre.
  const apres = bouton(page, "Parcourir les canaux");
  await apres.focus();
  await page.keyboard.press(precedent);
  await expect(bouton(page, "Options de général")).toBeFocused();
  await page.keyboard.press(precedent);
  await expect(bouton(page, "général")).toBeFocused();
  await page.keyboard.press(precedent);
  await expect(rangees(page).and(page.locator(":focus"))).toHaveCount(0);
  await page.keyboard.press(suivant);
  await expect(bouton(page, "général")).toBeFocused();
  await page.keyboard.press(suivant);
  await page.keyboard.press(suivant);
  await expect(apres).toBeFocused();
});

test("↑ et ↓ d'une rangée à l'autre, titres compris, Début et Fin aux bouts ; Entrée ouvre le canal (#1920)", async ({
  page,
  precedent,
}) => {
  const n = await rangees(page).count();
  await bouton(page, "général").focus();
  await page.keyboard.press("Home");
  await expect(rangees(page).first()).toBeFocused();
  await page.keyboard.press("ArrowUp");
  await expect(rangees(page).first()).toBeFocused();
  // Chaque rangée une fois, dans l'ordre de l'écran, et son contour se voit.
  for (let i = 1; i < n; i++) {
    await page.keyboard.press("ArrowDown");
    await expect(rangees(page).nth(i)).toBeFocused();
    await expect(rangees(page).nth(i)).toBeInViewport();
    await expect(rangees(page).nth(i)).not.toHaveCSS("outline-style", "none");
  }
  await page.keyboard.press("ArrowDown");
  await expect(rangees(page).last()).toBeFocused();
  await page.keyboard.press("Home");
  await page.keyboard.press("End");
  await expect(rangees(page).last()).toBeFocused();

  // Depuis « Options de … », les flèches repartent de la rangée.
  await bouton(page, "Options de café").focus();
  await page.keyboard.press(precedent);
  await expect(canaux(page).getByRole("button", { name: /^café(,|$)/ })).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("main", { name: "#café" })).toBeVisible();
});

test("une section se replie et se déplie sans perdre le focus ; son menu reste au clavier (#1920)", async ({
  page,
  suivant,
}) => {
  const titre = bouton(page, "Migration Mattermost");
  await titre.focus();
  await page.keyboard.press("Enter");
  await expect(titre).toHaveAttribute("aria-expanded", "false");
  await expect(titre).toBeFocused();
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("ArrowUp");
  await expect(titre).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(titre).toHaveAttribute("aria-expanded", "true");

  const options = bouton(page, "Options de la section Migration Mattermost");
  await page.keyboard.press(suivant);
  await expect(options).toBeFocused();
  await page.keyboard.press("Enter");
  const menu = page.getByRole("menu", { name: "Section Migration Mattermost" });
  await expect(menu.getByRole("menuitemradio").first()).toBeFocused();
  // Les flèches du menu ne changent pas de rangée.
  await page.keyboard.press("ArrowDown");
  await expect(menu.getByRole("menuitemradio").nth(1)).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(options).toBeFocused();
  // La section descend d'un rang : elle garde le focus.
  await page.keyboard.press("Enter");
  await menu.getByRole("menuitem", { name: /^Descendre/ }).focus();
  await page.keyboard.press("Enter");
  await expect(menu).toBeHidden();
  await expect(options).toBeFocused();
});

test("la rangée choisie disparaît ou change de section : le focus reste dans la liste (#1920)", async ({ page }) => {
  // Sa section se replie sans le clavier : la rangée qui a pris sa place.
  const cafe = canaux(page).getByRole("button", { name: /^café(,|$)/ });
  await cafe.focus();
  const rang = await rangees(page).evaluateAll((tous) => tous.indexOf(document.activeElement as HTMLElement));
  await bouton(page, "Canaux").evaluate((b: HTMLElement) => b.click());
  await expect(cafe).toHaveCount(0);
  const reste = await rangees(page).count();
  await expect(rangees(page).nth(Math.min(rang, reste - 1))).toBeFocused();
  await bouton(page, "Canaux").evaluate((b: HTMLElement) => b.click());

  // Rangé ailleurs par son menu : « Options de café » garde le focus, à sa nouvelle place.
  await bouton(page, "Options de café").focus();
  await page.keyboard.press("Enter");
  await page.getByRole("menuitemradio", { name: "Migration Mattermost" }).focus();
  await page.keyboard.press("Enter");
  await expect(bouton(page, "Options de café")).toBeFocused();
  await expect(bouton(page, "Options de café")).toBeInViewport();
});
