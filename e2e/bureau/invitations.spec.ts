// Invitations (#988), en mode démo : la section « Invitations » en tête de la liste, l'écran
// d'une invitation, « Rejoindre » et « Refuser ». Aucun essai de navigateur ne les jouait.
// Avec `?invitations`, la démo a deux invitations en attente : le canal séminaire-direction
// et une conversation privée avec Thomas Girard.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const canaux = (page: Page) => page.getByRole("navigation", { name: "Canaux" });
const titre = (page: Page) => page.getByRole("heading", { level: 1 });
const saisie = (page: Page) => page.getByRole("textbox", { name: /^Message dans / });
/** Les rangées d'une section de la liste, par leur nom accessible. */
const rangees = (page: Page, section: string) =>
  canaux(page)
    .locator(".section")
    .filter({ has: page.getByRole("button", { name: section, exact: true }) })
    .locator(".srow");
const invitation = (page: Page) => page.getByRole("main").locator(".invite").filter({ hasText: "Invitation à rejoindre" });

const avecInvitations = (depart: string) => `${depart}${depart.includes("?") ? "&" : "?"}invitations`;

test("les invitations sont en tête de la liste ; « Rejoindre » ouvre le canal et le range avec les autres (#988)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, avecInvitations(depart));
  // La section vient avant « Non lus », et chaque rangée dit qu'elle attend une réponse.
  await expect(canaux(page).locator(".section").first()).toContainText("Invitations");
  await expect(rangees(page, "Invitations")).toHaveCount(2);
  const seminaire = canaux(page).getByRole("button", {
    name: "séminaire-direction, sur invitation, invitation à rejoindre",
    exact: true,
  });
  await expect(seminaire).toBeVisible();
  await expect(
    canaux(page).getByRole("button", { name: "Thomas Girard, invitation à rejoindre", exact: true }),
  ).toBeVisible();
  // Rien à régler sur un canal où l'on n'est pas encore.
  await expect(canaux(page).getByRole("button", { name: "Options de séminaire-direction" })).toHaveCount(0);

  // L'invitation : le nom du canal, sa description, deux choix, et pas de zone de saisie.
  await seminaire.click();
  await expect(titre(page)).toHaveText("#séminaire-direction");
  await expect(invitation(page).getByRole("heading", { level: 2 })).toHaveText(
    "Invitation à rejoindre #séminaire-direction",
  );
  await expect(invitation(page)).toContainText("Préparation du séminaire de direction");
  await expect(invitation(page).getByRole("button")).toHaveText(["Refuser", "Rejoindre"]);
  await expect(saisie(page)).toHaveCount(0);

  await invitation(page).getByRole("button", { name: "Rejoindre", exact: true }).click();
  // Le canal est ouvert : on peut y écrire, et l'invitation a quitté l'écran.
  await expect(saisie(page)).toHaveAccessibleName("Message dans #séminaire-direction");
  await expect(saisie(page)).toBeFocused();
  await expect(invitation(page)).toHaveCount(0);
  await expect(titre(page)).toHaveText("#séminaire-direction");
  // Dans la liste, il a quitté « Invitations » pour « Canaux », avec son menu.
  await expect(rangees(page, "Invitations")).toHaveCount(1);
  await expect(
    rangees(page, "Canaux").and(page.getByRole("button", { name: "séminaire-direction, sur invitation", exact: true })),
  ).toHaveAttribute("aria-current", "page");
  await expect(canaux(page).getByRole("button", { name: "Options de séminaire-direction" })).toBeVisible();
  // Un membre de plus : vous.
  await expect(page.getByRole("button", { name: "Membres du canal : 8 membres" })).toBeVisible();
});

test("« Refuser » retire l'invitation ; la section disparaît avec la dernière (#988)", async ({ page, depart }) => {
  await ouvrirDemo(page, avecInvitations(depart));
  const thomas = canaux(page).getByRole("button", { name: /^Thomas Girard/ });
  await thomas.click();
  await expect(titre(page)).toHaveText("Thomas Girard");
  await expect(invitation(page).getByRole("heading", { level: 2 })).toHaveText("Invitation à rejoindre Thomas Girard");
  await expect(invitation(page)).toContainText("Vous avez été invité dans cette conversation.");
  await invitation(page).getByRole("button", { name: "Refuser", exact: true }).click();
  await expect(thomas).toHaveCount(0);
  await expect(invitation(page)).toHaveCount(0);
  // L'app revient au canal général, prête à écrire : le focus n'est pas perdu avec le bouton.
  await expect(titre(page)).toHaveText("#général");
  await expect(saisie(page)).toBeFocused();
  await expect(page.locator(".live-region")).toHaveText("Invitation refusée.");
  // L'autre invitation attend toujours.
  await expect(rangees(page, "Invitations")).toHaveCount(1);

  await canaux(page).getByRole("button", { name: /^séminaire-direction/ }).click();
  await invitation(page).getByRole("button", { name: "Refuser", exact: true }).click();
  await expect(canaux(page).getByRole("button", { name: /^séminaire-direction/ })).toHaveCount(0);
  await expect(canaux(page).getByRole("button", { name: "Invitations", exact: true })).toHaveCount(0);
  // Refusée, pas rejointe : le canal n'est nulle part dans la liste.
  await expect(canaux(page).locator(".section").first()).toContainText("Non lus");
});

test("sans invitation, pas de section « Invitations » (#988)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await expect(canaux(page).locator(".section").first()).toContainText("Non lus");
  await expect(canaux(page).getByRole("button", { name: "Invitations", exact: true })).toHaveCount(0);
});
