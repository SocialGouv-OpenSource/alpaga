// Clic droit sur un message (#2009) : « Plus d'actions » s'ouvre à l'endroit du clic. Le menu du
// système reste là où il sert : un lien, une image, une zone de saisie, du texte sélectionné.
import type { Locator, Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const menu = (page: Page) => page.getByRole("menu", { name: "Actions du message" });
/** Son texte, sans son nom ni son heure. */
const texteDe = (ligne: Locator) => ligne.locator('[id$="-text"]').first();
const message = (page: Page, texte: string) => page.locator("main .msg[data-id]").filter({ hasText: texte }).first();

/** Clic droit au milieu de `cible`. Rend l'endroit, et si le menu du système s'ouvre. */
async function clicDroit(page: Page, cible: Locator) {
  await cible.scrollIntoViewIfNeeded();
  const boite = (await cible.boundingBox())!;
  const x = Math.round(boite.x + boite.width / 2);
  const y = Math.round(boite.y + boite.height / 2);
  await page.evaluate(() => {
    const w = window as unknown as { systeme?: boolean };
    w.systeme = undefined;
    window.addEventListener("contextmenu", (e) => (w.systeme = !e.defaultPrevented), { once: true });
  });
  await page.mouse.click(x, y, { button: "right" });
  await expect.poll(() => page.evaluate(() => (window as unknown as { systeme?: boolean }).systeme)).toBeDefined();
  return { x, y, systeme: await page.evaluate(() => (window as unknown as { systeme?: boolean }).systeme) };
}

/** Le menu est entier dans la fenêtre. */
async function dansLaFenetre(page: Page) {
  const boite = (await menu(page).boundingBox())!;
  const fenetre = page.viewportSize()!;
  expect(boite.x).toBeGreaterThanOrEqual(0);
  expect(boite.y).toBeGreaterThanOrEqual(0);
  expect(boite.x + boite.width).toBeLessThanOrEqual(fenetre.width);
  expect(boite.y + boite.height).toBeLessThanOrEqual(fenetre.height);
  return boite;
}

test("sur le texte : le menu s'ouvre à l'endroit du clic, et rend le focus au message", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const ligne = message(page, "séminaire de direction");
  const { x, y, systeme } = await clicDroit(page, texteDe(ligne));
  expect(systeme).toBe(false);
  const boite = await dansLaFenetre(page);
  expect(Math.abs(boite.x - x)).toBeLessThanOrEqual(1);
  // Trop bas pour tenir dessous, il remonte juste ce qu'il faut.
  const place = page.viewportSize()!.height - boite.height - 8;
  expect(Math.abs(boite.y - Math.min(y, place))).toBeLessThanOrEqual(1);
  // Sur Mac, le clic droit sélectionne le mot visé : il ne le reste pas.
  expect(await page.evaluate(() => String(getSelection()))).toBe("");

  const choix = menu(page).getByRole("menuitem");
  await expect(choix.first()).toBeFocused();
  await page.keyboard.press("ArrowDown");
  await expect(choix.nth(1)).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(menu(page)).toBeHidden();
  await expect(ligne).toBeFocused();
});

test("un choix sans fenêtre rend le focus au message, pas au bouton « ⋯ »", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const ligne = message(page, "séminaire de direction");
  await clicDroit(page, texteDe(ligne));
  await menu(page).getByRole("menuitem", { name: "Copier le texte" }).press("Enter");
  await expect(menu(page)).toBeHidden();
  // Le temps que le focus aurait été rendu au bouton, une image plus tard.
  await page.evaluate(() => new Promise((fin) => requestAnimationFrame(() => requestAnimationFrame(fin))));
  await expect(ligne).toBeFocused();
});

test("une fenêtre ouverte depuis ce menu rend le focus au message", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const ligne = message(page, "séminaire de direction");
  await clicDroit(page, texteDe(ligne));
  await menu(page).getByRole("menuitem", { name: "Me le rappeler…" }).click();
  await expect(page.getByRole("dialog", { name: "Me le rappeler" })).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog", { name: "Me le rappeler" })).toBeHidden();
  await expect(ligne).toBeFocused();
});

test("sur un lien, du texte sélectionné ou la zone de saisie : le menu du système", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const ligne = message(page, "séminaire de direction");
  const texte = texteDe(ligne);
  await texte.evaluate((el) => getSelection()!.selectAllChildren(el));
  expect((await clicDroit(page, texte)).systeme).toBe(true);
  await expect(menu(page)).toHaveCount(0);
  expect(await page.evaluate(() => String(getSelection()))).not.toBe("");

  expect((await clicDroit(page, page.locator("main .composer textarea"))).systeme).toBe(true);
  await expect(menu(page)).toHaveCount(0);

  await page.getByRole("navigation", { name: "Canaux" }).getByRole("button", { name: /^migration-tchap(,|$)/ }).click();
  const lien = page.locator("main .msg[data-id]").getByRole("link", { name: /premiers pas/ });
  expect((await clicDroit(page, lien)).systeme).toBe(true);
  await expect(menu(page)).toHaveCount(0);
});

test("près du bas, et dans un fil : le menu tient dans la fenêtre", async ({ page, depart }) => {
  await page.setViewportSize({ width: 1280, height: 480 });
  await ouvrirDemo(page, depart);
  const dernier = page.locator("main .msg[data-id]").last();
  const { y } = await clicDroit(page, texteDe(dernier));
  const boite = await dansLaFenetre(page);
  expect(boite.y).toBeLessThan(y);
  await page.keyboard.press("Escape");

  await dernier.getByRole("button", { name: "Répondre dans le fil" }).press("Enter");
  const fil = page.getByRole("complementary", { name: "Fil de discussion" });
  const racine = fil.locator(".msg[data-id]").first();
  expect((await clicDroit(page, texteDe(racine))).systeme).toBe(false);
  await dansLaFenetre(page);
  // « Marquer comme non lu » n'est que dans le canal : c'est bien le menu du fil.
  await expect(menu(page).getByRole("menuitem", { name: "Marquer comme non lu" })).toHaveCount(0);
  await page.keyboard.press("Escape");
  await expect(racine).toBeFocused();
  await expect(fil).toBeVisible();
});

test("Maj F10 et la touche Menu : sur le message choisi au clavier", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const ligne = message(page, "séminaire de direction");
  for (const touche of ["Shift+F10", "ContextMenu"]) {
    await ligne.focus();
    await page.keyboard.press(touche);
    await expect(menu(page).getByRole("menuitem").first()).toBeFocused();
    await dansLaFenetre(page);
    await page.keyboard.press("Escape");
    await expect(menu(page)).toBeHidden();
    await expect(ligne).toBeFocused();
  }
});
