// Après un choix de menu qui n'ouvre pas de fenêtre, le focus revient au bouton du menu
// (#386, RGAA 12.8) : au clavier comme au lecteur d'écran, on sait où l'on est. Après un
// clic ailleurs, il va là où l'on a cliqué.
import { expect, ouvrirDemo, test } from "../outils";

test("« Copier le lien du canal » : le focus revient au nom du canal", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const nom = page.getByRole("main").getByRole("button", { name: "#général", exact: true });
  await nom.focus();
  await page.keyboard.press("Enter");
  const menu = page.getByRole("menu", { name: /^Canal / });
  await expect(menu).toBeVisible();
  await menu.getByRole("menuitem", { name: "Copier le lien du canal" }).focus();
  await page.keyboard.press("Enter");
  await expect(menu).toBeHidden();
  await expect(nom).toBeFocused();
});

test("« Ranger » un canal ailleurs : le focus suit son bouton « … » jusqu'à sa nouvelle place", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  const canaux = page.getByRole("navigation", { name: "Canaux" });
  const ranger = canaux.getByRole("button", { name: "Options de café" });
  await ranger.focus();
  await page.keyboard.press("Enter");
  const menu = page.getByRole("menu", { name: "Canal café" });
  await expect(menu).toBeVisible();
  await menu.getByRole("menuitemradio", { name: "Favoris" }).focus();
  await page.keyboard.press("Enter");
  await expect(menu).toBeHidden();
  // Le canal est passé dans Favoris : sa rangée y est recréée, et reprend le focus.
  const bouton = canaux.getByRole("button", { name: "Options de café" });
  await expect
    .poll(() => bouton.evaluate((b) => b.closest(".section")?.querySelector(".section-h")?.textContent?.trim()))
    .toBe("Favoris");
  await expect(bouton).toBeFocused();
});

test("menu fermé par un clic ailleurs : le focus n'est pas ramené au bouton", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const nom = page.getByRole("main").getByRole("button", { name: "#général", exact: true });
  await nom.click();
  const menu = page.getByRole("menu", { name: /^Canal / });
  await expect(menu).toBeVisible();
  const zone = await page.locator("main .scroller").boundingBox();
  await page.mouse.click((zone?.x ?? 0) + (zone?.width ?? 0) / 2, (zone?.y ?? 0) + 20);
  await expect(menu).toBeHidden();
  // Le temps que le focus aurait été rendu, une image plus tard.
  await page.evaluate(() => new Promise((fin) => requestAnimationFrame(() => requestAnimationFrame(fin))));
  await expect(nom).not.toBeFocused();
});
