// Messages d'état des fenêtres (#1462, RGAA 7.5) : une recherche sans résultat et l'essai de
// notification sont dits aux lecteurs d'écran, sans que le focus bouge.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const annonce = (page: Page) => page.locator('.live-region[role="status"]');

test("« Parcourir les canaux » : aucun canal trouvé", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await page.getByRole("button", { name: "Parcourir les canaux", exact: true }).first().click();
  const champ = page.getByRole("dialog").getByRole("searchbox").or(page.getByRole("dialog").getByRole("textbox")).first();
  await champ.fill("zzzzqq");
  await expect(annonce(page)).toHaveText("Aucun canal ne correspond.");
  await expect(champ).toBeFocused();
});

test("« Transférer » : aucune destination trouvée", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const message = page.locator("main .msg[data-id]").last();
  await message.hover();
  await message.getByRole("button", { name: "Plus d’actions" }).click();
  await page.getByRole("menuitem", { name: "Transférer…" }).click();
  const champ = page.getByRole("combobox", { name: "Transférer vers" });
  await champ.fill("zzzzqq");
  await expect(annonce(page)).toHaveText("Aucun canal ni conversation ne correspond.");
  await expect(champ).toBeFocused();
});

test("« Nouveau message » : personne trouvé", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await page.getByRole("button", { name: "Créer", exact: true }).click();
  await page.getByRole("menuitem", { name: /^Nouveau message/ }).click();
  await page.getByRole("dialog").locator("input:not([type=checkbox])").first().fill("zzzzqq");
  await expect(annonce(page)).toHaveText(/^Personne ne correspond/);
});

test("« Notifications » : l'essai de notification", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await page.getByRole("button", { name: /^Mon compte/ }).first().click();
  await page.getByRole("menuitem", { name: /^Notifications/ }).click();
  await page.getByRole("button", { name: "Essayer une notification" }).click();
  await expect(annonce(page)).toHaveText("En démo, aucune notification n’est envoyée.");
});
