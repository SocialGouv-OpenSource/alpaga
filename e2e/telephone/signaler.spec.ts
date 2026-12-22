// Signaler un message à la modération de Tchap, au téléphone (#825), en mode démo :
// « Signaler… » dans la feuille d'actions d'un message d'un autre, puis la même fenêtre que
// sur ordinateur (#784) : un motif facultatif, et l'envoi. Ses propres messages et le refus
// de Tchap : #891.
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

test("un de ses propres messages ne se signale pas (#891)", async ({ page, depart }) => {
  const canal = await ouvrirCanal(page, depart, "général");
  await canal.getByRole("textbox", { name: /^Message dans / }).fill("Un message de ma part");
  await canal.getByRole("button", { name: "Envoyer" }).tap();
  const message = canal.locator(".msg[data-id]").filter({ hasText: "Un message de ma part" }).first();
  await expect(message).toBeVisible();
  const feuille = await actions(page, message);
  await expect(feuille.getByRole("button", { name: "Supprimer" })).toBeVisible();
  await expect(feuille.getByRole("button", { name: "Signaler…" })).toHaveCount(0);
});

test("Tchap refuse : l'erreur s'affiche dans la fenêtre, un second envoi passe (#891)", async ({ page, depart }) => {
  const canal = await ouvrirCanal(page, `${depart}${depart.includes("?") ? "&" : "?"}refus-signalement`, "général");
  const message = canal.locator(".msg[data-id]").filter({ hasText: "tu nous fais le point" }).first();
  const feuille = await actions(page, message);
  await feuille.getByRole("button", { name: "Signaler…" }).tap();

  const fenetre = page.getByRole("dialog", { name: "Signaler le message" });
  const motif = fenetre.getByRole("textbox", { name: /^Motif/ });
  await motif.fill("Hameçonnage");
  const signaler = fenetre.getByRole("button", { name: "Signaler", exact: true });
  await signaler.tap();
  await expect(fenetre.getByRole("alert")).toHaveText("Tchap ne répond pas.");
  await expect(motif).toHaveValue("Hameçonnage");
  await expect(page.locator(".toast").filter({ hasText: "Message signalé" })).toHaveCount(0);

  await signaler.tap();
  await expect(fenetre).toBeHidden();
  await expect(page.locator(".toast")).toContainText("Message signalé à la modération de Tchap.");
});
