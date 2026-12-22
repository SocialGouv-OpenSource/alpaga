// Signaler un message à la modération de Tchap (#784), en mode démo : « Signaler… » dans
// « Plus d'actions » d'un message d'un autre, un motif facultatif, et une confirmation qui dit
// qui reçoit le signalement.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const message = (page: Page, texte: string) =>
  page.getByRole("main").locator(".msg[data-id]").filter({ hasText: texte }).first();
const actions = (page: Page) => page.getByRole("menu", { name: "Actions du message" });

async function ouvrirActions(page: Page, texte: string) {
  await message(page, texte).hover();
  await message(page, texte).getByRole("button", { name: "Plus d’actions" }).click();
  await expect(actions(page)).toBeVisible();
}

test("signaler le message d'un autre, avec un motif (#784)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await ouvrirActions(page, "tu nous fais le point");
  await actions(page).getByRole("menuitem", { name: "Signaler…" }).click();

  const fenetre = page.getByRole("dialog", { name: "Signaler le message" });
  await expect(fenetre).toContainText("équipe de modération de Tchap");
  await expect(fenetre).toContainText("tu nous fais le point");
  const motif = fenetre.getByRole("textbox", { name: /^Motif/ });
  await expect(motif).toBeFocused();
  await motif.fill("Hameçonnage");
  await fenetre.getByRole("button", { name: "Signaler", exact: true }).click();
  await expect(fenetre).toBeHidden();
  await expect(page.locator(".toast")).toContainText("Message signalé à la modération de Tchap.");
});

test("un de ses propres messages ne se signale pas (#784)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const saisie = page.getByRole("textbox", { name: /^Message dans / });
  await saisie.fill("Un message de ma part");
  await saisie.press("Enter");
  await ouvrirActions(page, "Un message de ma part");
  await expect(actions(page).getByRole("menuitem", { name: "Supprimer" })).toBeVisible();
  await expect(actions(page).getByRole("menuitem", { name: "Signaler…" })).toHaveCount(0);
});
