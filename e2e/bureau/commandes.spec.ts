// Commandes « / » (#742), comme dans Mattermost, en mode démo : la liste filtrée qui s'ouvre à
// la frappe de « / », et une commande inconnue qui ne part pas comme texte.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const saisie = (page: Page) => page.getByRole("textbox", { name: /^Message dans / });
const liste = (page: Page) => page.getByRole("listbox", { name: "Commandes" });
const derniereLigne = (page: Page) => page.getByRole("main").locator(".msg[data-id]").last();

test("« / » ouvre la liste des commandes, filtrée par la frappe ; Entrée en insère une (#742)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await saisie(page).focus();
  await page.keyboard.type("/");
  await expect(liste(page).getByRole("option")).toHaveCount(10);
  await page.keyboard.type("m");
  await expect(liste(page).getByRole("option")).toHaveText([/^\/me action/, /^\/msg @personne/, /^\/mute/]);
  await expect(liste(page).getByRole("option").first()).toHaveAttribute("aria-selected", "true");
  await page.keyboard.press("Enter");
  await expect(saisie(page)).toHaveValue("/me ");
  await expect(liste(page)).toHaveCount(0);

  await page.keyboard.type("salue l'équipe");
  await page.keyboard.press("Enter");
  await expect(saisie(page)).toHaveValue("");
  await expect(derniereLigne(page)).toContainText("salue l'équipe");
  await expect(derniereLigne(page)).toContainText("*");
});

test("une commande inconnue ne part pas : le texte reste, la raison s'affiche (#742)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  // Le dernier message, noté une fois affiché : compter les messages aussitôt donnait
  // parfois zéro dans WebKit (#855).
  await expect(derniereLigne(page)).toBeVisible();
  const id = (await derniereLigne(page).getAttribute("data-id")) ?? "";
  expect(id).not.toBe("");
  await saisie(page).fill("/statut en réunion");
  await saisie(page).press("Enter");
  await expect(page.locator(".toast")).toContainText("Commande inconnue");
  await expect(saisie(page)).toHaveValue("/statut en réunion");
  // Rien n'est parti : ce message est toujours le dernier, et aucun ne dit « /statut ».
  await expect(derniereLigne(page)).toHaveAttribute("data-id", id);
  await expect(page.getByRole("main").locator(".msg").filter({ hasText: "/statut" })).toHaveCount(0);
});
