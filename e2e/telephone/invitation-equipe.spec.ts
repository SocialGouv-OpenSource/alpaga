// Invitation à une équipe au téléphone (#1080), en mode démo : la ligne sous « Invitations »,
// dans chaque équipe, la fenêtre du bureau pour répondre, puis l'équipe affichée ou la ligne
// retirée. Avec `?invitation-equipe`, la démo en a une. Ce que dit la fenêtre, et le refus du
// serveur, sont essayés au bureau (`bureau/invitation-equipe.spec.ts`).
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const avec = (depart: string, parametre: string) => `${depart}${depart.includes("?") ? "&" : "?"}${parametre}`;
const ecran = (page: Page) => page.getByRole("region", { name: "Canaux" });
const ligne = (page: Page) =>
  ecran(page).getByRole("button", { name: "Équipe Transformation numérique, invitation à rejoindre", exact: true });
const fenetre = (page: Page) => page.getByRole("dialog", { name: "Invitation à une équipe" });
const equipes = (page: Page) => page.getByRole("dialog", { name: "Équipes" });

/** Ouvre le tiroir des équipes par le bouton de l'en-tête. */
async function ouvrirEquipes(page: Page) {
  await ecran(page).getByRole("button", { name: /^Équipes/ }).tap();
  await expect(equipes(page)).toBeVisible();
}

test("acceptée depuis la liste, l'équipe s'ouvre et rejoint le tiroir (#1080)", async ({ page, depart }) => {
  await ouvrirDemo(page, avec(depart, "invitation-equipe"));
  // En tête de la liste, dans chaque équipe : l'invitation n'est d'aucune.
  await expect(ecran(page).locator(".m-section").first()).toContainText("Invitations");
  await expect(ligne(page)).toContainText("Invitation à rejoindre");
  await ouvrirEquipes(page);
  await expect(equipes(page).getByRole("button", { name: /^Transformation numérique/ })).toHaveCount(0);
  await equipes(page).getByRole("button", { name: /^Projet Atlas/ }).tap();
  await expect(ligne(page)).toBeVisible();

  await ligne(page).tap();
  await expect(fenetre(page)).toContainText("Thomas Girard vous invite à rejoindre cette équipe.");
  // Le retour du système ferme la fenêtre sans répondre.
  await page.goBack();
  await expect(fenetre(page)).toHaveCount(0);
  await ligne(page).tap();
  await fenetre(page).getByRole("button", { name: "Rejoindre l’équipe" }).tap();

  await expect(fenetre(page)).toHaveCount(0);
  await expect(ecran(page).getByRole("heading", { level: 1 })).toContainText("Transformation numérique");
  await expect(ligne(page)).toHaveCount(0);
  await expect(ecran(page).getByRole("button", { name: "Invitations", exact: true })).toHaveCount(0);
  await ouvrirEquipes(page);
  await expect(equipes(page).getByRole("button", { name: /^Transformation numérique/ })).toHaveAttribute(
    "aria-pressed",
    "true",
  );
});

test("refusée, la ligne disparaît et l'équipe affichée ne change pas (#1080)", async ({ page, depart }) => {
  await ouvrirDemo(page, avec(depart, "invitation-equipe"));
  const titre = ecran(page).getByRole("heading", { level: 1 });
  const avant = (await titre.textContent()) ?? "";
  await ligne(page).tap();
  await fenetre(page).getByRole("button", { name: "Refuser" }).tap();
  await expect(fenetre(page)).toHaveCount(0);
  await expect(ligne(page)).toHaveCount(0);
  await expect(titre).toHaveText(avant);
});
