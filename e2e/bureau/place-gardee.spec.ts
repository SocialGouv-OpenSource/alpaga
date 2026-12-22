// Un canal garde sa place dans la liste jusqu'au prochain canal ouvert (#857), comme dans
// Mattermost : lu, ou marqué lu ou non lu, il ne saute pas sous le pointeur.
import type { Page } from "@playwright/test";
import { expect, immobile, ouvrirDemo, test } from "../outils";

const canaux = (page: Page) => page.getByRole("navigation", { name: "Canaux" });
const section = (page: Page, nom: string) =>
  canaux(page)
    .locator(".section")
    .filter({ has: page.getByRole("button", { name: nom, exact: true }) });
const rangee = (page: Page, nom: string) => canaux(page).getByRole("button", { name: new RegExp(`^${nom}(,|$)`) });

test("lire un canal de « Non lus », puis cliquer aussitôt la rangée suivante ouvre bien celle-ci", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await immobile(page);
  const lignes = section(page, "Non lus").locator(".srow");
  await expect(lignes.nth(1)).toBeVisible();
  const visee = (await lignes.nth(1).locator(".ellipsis").innerText()).trim();
  const place = (await lignes.nth(1).boundingBox())!;
  await lignes.nth(0).click();
  // Le second clic, à la place mesurée avant le premier : la liste n'a pas bougé.
  await page.mouse.click(place.x + place.width / 2, place.y + place.height / 2);
  await expect(page.getByRole("heading", { level: 1, name: new RegExp(visee) })).toBeVisible();
});

test("marqué non lu depuis la liste, un canal reste dans sa section jusqu'au prochain canal ouvert", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await rangee(page, "café").click();
  await canaux(page).getByRole("button", { name: "Options de général" }).click();
  await page.getByRole("menuitem", { name: "Marquer comme non lu" }).click();
  await expect(section(page, "Canaux").getByRole("button", { name: /^général(,|$)/ })).toBeVisible();
  await expect(section(page, "Non lus").getByRole("button", { name: /^général(,|$)/ })).toHaveCount(0);

  await rangee(page, "prestataires").click();
  await expect(section(page, "Non lus").getByRole("button", { name: /^général(,|$)/ })).toBeVisible();
});
