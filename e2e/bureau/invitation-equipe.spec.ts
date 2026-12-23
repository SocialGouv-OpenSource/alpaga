// Invitation à une équipe (#1080), en mode démo : une ligne dans « Invitations », une fenêtre
// pour répondre, l'équipe dans la barre latérale une fois acceptée. Avec `?invitation-equipe`,
// la démo en a une ; avec `?refus-invitation-equipe`, Tchap refuse la première réponse.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const avec = (depart: string, parametre: string) => `${depart}${depart.includes("?") ? "&" : "?"}${parametre}`;
const canaux = (page: Page) => page.getByRole("navigation", { name: "Canaux" });
const equipes = (page: Page) => page.getByRole("navigation", { name: "Équipes" });
const ligne = (page: Page) =>
  canaux(page).getByRole("button", { name: "Équipe Transformation numérique, invitation à rejoindre", exact: true });
const fenetre = (page: Page) => page.getByRole("dialog", { name: "Invitation à une équipe" });
const equipe = (page: Page) => equipes(page).getByRole("button", { name: /^Transformation numérique/ });

test("acceptée, l'équipe apparaît dans la barre latérale et s'ouvre (#1080)", async ({ page, depart }) => {
  await ouvrirDemo(page, avec(depart, "invitation-equipe"));
  // En tête de la liste, dans chaque équipe : l'invitation n'est d'aucune.
  await expect(canaux(page).locator(".section").first()).toContainText("Invitations");
  await expect(ligne(page)).toBeVisible();
  await equipes(page).getByRole("button").nth(1).click();
  await expect(ligne(page)).toBeVisible();
  await expect(equipe(page)).toHaveCount(0);

  await ligne(page).click();
  await expect(fenetre(page)).toContainText("Équipe Transformation numérique");
  await expect(fenetre(page)).toContainText("Thomas Girard vous invite à rejoindre cette équipe.");
  await expect(fenetre(page)).toContainText("Les projets communs des directions");
  // Fermer sans répondre laisse l'invitation en attente.
  await page.keyboard.press("Escape");
  await expect(fenetre(page)).toHaveCount(0);
  await ligne(page).click();
  await fenetre(page).getByRole("button", { name: "Rejoindre l’équipe" }).click();

  await expect(fenetre(page)).toHaveCount(0);
  await expect(equipe(page)).toHaveAttribute("aria-pressed", "true");
  await expect(canaux(page).getByRole("heading", { level: 2 })).toContainText("Transformation numérique");
  await expect(ligne(page)).toHaveCount(0);
  await expect(canaux(page).getByRole("button", { name: "Invitations", exact: true })).toHaveCount(0);
});

test("refusée, l'invitation disparaît et l'équipe n'apparaît pas (#1080)", async ({ page, depart }) => {
  await ouvrirDemo(page, avec(depart, "invitation-equipe"));
  await ligne(page).click();
  await fenetre(page).getByRole("button", { name: "Refuser" }).click();
  await expect(fenetre(page)).toHaveCount(0);
  await expect(ligne(page)).toHaveCount(0);
  await expect(equipe(page)).toHaveCount(0);
});

test("si Tchap refuse la réponse, la fenêtre le dit et l'invitation reste (#1080)", async ({ page, depart }) => {
  await ouvrirDemo(page, avec(depart, "refus-invitation-equipe"));
  await ligne(page).click();
  const rejoindre = fenetre(page).getByRole("button", { name: "Rejoindre l’équipe" });
  await rejoindre.click();
  await expect(fenetre(page).getByRole("alert")).toHaveText("Tchap ne répond pas.");
  await expect(ligne(page)).toBeAttached();
  await rejoindre.click();
  await expect(equipe(page)).toHaveAttribute("aria-pressed", "true");
});
