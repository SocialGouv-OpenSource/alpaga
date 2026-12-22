// Signaler un message à la modération de Tchap (#784), en mode démo : « Signaler… » dans
// « Plus d'actions » d'un message d'un autre, un motif facultatif, et une confirmation qui dit
// qui reçoit le signalement. Le refus de Tchap, l'annulation et l'envoi sans motif : #891.
// Avec `?refus-signalement`, la démo refuse le premier signalement, puis accepte le suivant.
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

const fenetre = (page: Page) => page.getByRole("dialog", { name: "Signaler le message" });
const confirmation = (page: Page) => page.locator(".toast").filter({ hasText: "Message signalé" });

async function demanderLeSignalement(page: Page) {
  await ouvrirActions(page, "tu nous fais le point");
  await actions(page).getByRole("menuitem", { name: "Signaler…" }).click();
  await expect(fenetre(page)).toBeVisible();
}

test("Tchap refuse : l'erreur s'affiche, la fenêtre et le motif restent, un second envoi passe (#891)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, `${depart}${depart.includes("?") ? "&" : "?"}refus-signalement`);
  await demanderLeSignalement(page);
  const motif = fenetre(page).getByRole("textbox", { name: /^Motif/ });
  await motif.fill("Hameçonnage");
  const signaler = fenetre(page).getByRole("button", { name: "Signaler", exact: true });
  await signaler.click();

  await expect(fenetre(page).getByRole("alert")).toHaveText("Tchap ne répond pas.");
  // Rien n'est parti : pas de confirmation, et le motif n'est pas à ressaisir.
  await expect(confirmation(page)).toHaveCount(0);
  await expect(motif).toHaveValue("Hameçonnage");
  await expect(signaler).toBeEnabled();

  await signaler.click();
  await expect(fenetre(page)).toBeHidden();
  await expect(confirmation(page)).toBeVisible();
});

test("« Annuler » et Échap ferment sans rien envoyer, et le motif n'est pas gardé (#891)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await demanderLeSignalement(page);
  await fenetre(page).getByRole("textbox", { name: /^Motif/ }).fill("Un motif abandonné");
  await fenetre(page).getByRole("button", { name: "Annuler" }).click();
  await expect(fenetre(page)).toBeHidden();
  await expect(confirmation(page)).toHaveCount(0);

  await demanderLeSignalement(page);
  await expect(fenetre(page).getByRole("textbox", { name: /^Motif/ })).toHaveValue("");
  await page.keyboard.press("Escape");
  await expect(fenetre(page)).toBeHidden();
  await expect(confirmation(page)).toHaveCount(0);
});

test("canal chiffré : la fenêtre dit que la modération ne lit pas le message ; sans motif, il part (#891)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await demanderLeSignalement(page);
  await expect(fenetre(page)).toContainText("Ce canal est chiffré : elle ne peut pas lire le message.");
  await expect(fenetre(page)).toContainText("L’auteur du message n’en est pas prévenu.");
  const motif = fenetre(page).getByRole("textbox", { name: /^Motif/ });
  // Le champ est lu avec l'explication : c'est elle qui dit pourquoi écrire un motif.
  await expect(motif).toHaveAccessibleDescription(/Ce canal est chiffré/);
  await expect(motif).toHaveValue("");
  await fenetre(page).getByRole("button", { name: "Signaler", exact: true }).click();
  await expect(fenetre(page)).toBeHidden();
  await expect(confirmation(page)).toBeVisible();
});
