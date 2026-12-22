// Signaler un message à la modération de Tchap, au téléphone (#825), en mode démo :
// « Signaler… » dans la feuille d'actions d'un message d'un autre, puis la même fenêtre que
// sur ordinateur (#784) : un motif facultatif, et l'envoi.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

async function ouvrirCanal(page: Page, depart: string, nom: string) {
  await ouvrirDemo(page, depart);
  await page
    .getByRole("region", { name: "Canaux" })
    .getByRole("button", { name: new RegExp(`^${nom}(,|$)`) })
    .tap();
  return page.getByRole("region", { name: `#${nom}` });
}

/** La feuille d'actions d'un message, par « Plus d'actions », comme au clavier. */
async function actions(page: Page, message: ReturnType<Page["locator"]>) {
  await message.getByRole("button", { name: "Plus d’actions" }).focus();
  await page.keyboard.press("Enter");
  const feuille = page.getByRole("dialog", { name: "Actions du message" });
  await expect(feuille).toBeVisible();
  return feuille;
}

test("signaler le message d'un autre depuis sa feuille d'actions (#825)", async ({ page, depart }) => {
  const canal = await ouvrirCanal(page, depart, "général");
  const message = canal.locator(".msg[data-id]").filter({ hasText: "tu nous fais le point" }).first();
  const feuille = await actions(page, message);
  await feuille.getByRole("button", { name: "Signaler…" }).tap();
  await expect(feuille).toBeHidden();

  const fenetre = page.getByRole("dialog", { name: "Signaler le message" });
  await expect(fenetre).toContainText("équipe de modération de Tchap");
  await fenetre.getByRole("textbox", { name: /^Motif/ }).fill("Hameçonnage");
  await fenetre.getByRole("button", { name: "Signaler", exact: true }).tap();
  await expect(fenetre).toBeHidden();
  await expect(page.locator(".toast")).toContainText("Message signalé à la modération de Tchap.");
});
