// Vérification de la session (#890), bureau et téléphone : l'écran « Vérifiez cette session »
// d'un nouvel appareil, par un autre appareil (comparaison d'emojis) ou par la clé de
// récupération, puis la même vérification ouverte plus tard depuis un message illisible.
// La démo s'ouvre sur cet écran avec `?session-a-verifier` : l'autre appareil y est simulé,
// une clé qui commence par « Es » est acceptée, toute autre est refusée.
// Le chiffrement lui-même est essayé contre un vrai serveur (`matrix/reel_tests.rs`).

import type { Locator, Page } from "@playwright/test";
import { expect, focusDans, sansNom, test } from "../outils";
import { SAS_EMOJIS } from "../../src/lib/sas";

const CLE_REFUSEE = "Clé de récupération incorrecte. Vérifiez-la et réessayez.";

/** Ouvre la démo sur l'écran de vérification. */
async function ouvrirAVerifier(page: Page, depart: string) {
  await page.goto(`${depart}${depart.includes("?") ? "&" : "?"}session-a-verifier`);
  await expect(page.getByRole("heading", { level: 1, name: "Vérifiez cette session" })).toBeVisible();
}

/** L'app ouverte : la liste des canaux au téléphone, la conversation au bureau. */
const appOuverte = (page: Page) => page.locator(".m-app, main .msg[data-id]").first();

const appuyer = (cible: Locator, isMobile: boolean) => (isMobile ? cible.tap() : cible.click());

/** Les sept emojis affichés, par leur nom. */
async function attendreLesEmojis(page: Page): Promise<Locator> {
  const emojis = page.getByRole("list", { name: "Emojis à comparer" });
  await expect(emojis.getByRole("listitem")).toHaveCount(7);
  return emojis;
}

test("écran de vérification : titre, zone principale, trois choix nommés", async ({ page, depart }) => {
  await ouvrirAVerifier(page, depart);
  await expect(page).toHaveTitle("Vérifiez cette session – Alpaga");
  await expect(page.getByRole("main")).toHaveCount(1);
  await expect(page.getByRole("main")).toContainText("Pour lire vos messages chiffrés");
  for (const nom of ["Vérifier avec un autre appareil", "Saisir ma clé de récupération", "Plus tard"]) {
    await expect(page.getByRole("button", { name: nom, exact: true })).toBeVisible();
  }
  expect(await sansNom(page)).toEqual([]);
});

test("par un autre appareil : sept emojis nommés, « Ils correspondent », puis l'app", async ({
  page,
  depart,
  isMobile,
}) => {
  await ouvrirAVerifier(page, depart);
  await appuyer(page.getByRole("button", { name: "Vérifier avec un autre appareil" }), isMobile);
  await expect(page.getByText("En attente de votre autre appareil…")).toBeVisible();
  await expect(page.getByRole("button", { name: "Renvoyer la demande" })).toBeVisible();

  const emojis = await attendreLesEmojis(page);
  // Chaque emoji a son nom en français, celui de la table de Matrix : c'est lui qu'un
  // lecteur d'écran lit, le symbole lui est caché.
  const noms = new Set(SAS_EMOJIS.map(([, nom]) => nom));
  for (const ligne of await emojis.getByRole("listitem").all()) {
    const nom = (await ligne.locator(".sas-label").textContent()) ?? "";
    expect(noms, `nom inconnu : « ${nom} »`).toContain(nom);
    await expect(ligne.locator(".sas-symbol")).toHaveAttribute("aria-hidden", "true");
  }
  expect(await sansNom(page)).toEqual([]);

  await appuyer(page.getByRole("button", { name: "Ils correspondent" }), isMobile);
  await expect(page.getByText("En attente de la confirmation sur l’autre appareil…")).toBeVisible();
  await expect(appOuverte(page)).toBeVisible();
  await expect(page.getByRole("heading", { name: "Vérifiez cette session" })).toHaveCount(0);
});

test("les emojis ne correspondent pas : la vérification est annulée, et se relance", async ({
  page,
  depart,
  isMobile,
}) => {
  await ouvrirAVerifier(page, depart);
  await appuyer(page.getByRole("button", { name: "Vérifier avec un autre appareil" }), isMobile);
  await attendreLesEmojis(page);
  await appuyer(page.getByRole("button", { name: "Ils ne correspondent pas" }), isMobile);

  await expect(page.getByRole("alert")).toContainText("Les emojis ne correspondaient pas");
  await expect(page.getByRole("list", { name: "Emojis à comparer" })).toHaveCount(0);
  // L'app ne s'est pas ouverte.
  await expect(page.getByRole("heading", { level: 1, name: "Vérifiez cette session" })).toBeVisible();

  await appuyer(page.getByRole("button", { name: "Réessayer" }), isMobile);
  await expect(page.getByText("En attente de votre autre appareil…")).toBeVisible();
  await expect(page.getByRole("alert")).toHaveCount(0);
  // « Annuler » ramène au choix de la méthode.
  await appuyer(page.getByRole("button", { name: "Annuler" }), isMobile);
  await expect(page.getByRole("button", { name: "Saisir ma clé de récupération" })).toBeVisible();
});

test("par la clé de récupération : une clé refusée le dit, une clé acceptée ouvre l'app", async ({
  page,
  depart,
  isMobile,
}) => {
  await ouvrirAVerifier(page, depart);
  await appuyer(page.getByRole("button", { name: "Saisir ma clé de récupération" }), isMobile);
  const cle = page.getByLabel("Clé de récupération ou phrase de sécurité");
  await expect(cle).toBeFocused();
  // La clé ne s'affiche pas en clair, et le navigateur ne la retient pas.
  await expect(cle).toHaveAttribute("type", "password");
  await expect(cle).toHaveAttribute("autocomplete", "off");
  const verifier = page.getByRole("button", { name: "Vérifier cette session" });
  await expect(verifier).toBeDisabled();
  expect(await sansNom(page)).toEqual([]);

  // « Retour » ramène au choix, sans rien envoyer.
  await appuyer(page.getByRole("button", { name: "Retour" }), isMobile);
  await appuyer(page.getByRole("button", { name: "Saisir ma clé de récupération" }), isMobile);

  await cle.fill("une clé qui n'est pas la bonne");
  await appuyer(verifier, isMobile);
  await expect(page.getByRole("alert")).toHaveText(CLE_REFUSEE);
  // La saisie reste à l'écran : la personne corrige sa clé sans tout refaire.
  await expect(cle).toBeVisible();
  await expect(page.getByRole("heading", { level: 1, name: "Vérifiez cette session" })).toBeVisible();

  await cle.fill("EsTc clé de la démo");
  await appuyer(verifier, isMobile);
  await expect(appOuverte(page)).toBeVisible();
  await expect(page.getByRole("heading", { name: "Vérifiez cette session" })).toHaveCount(0);
});

test("clé tapée sans réseau : elle n'est pas dite incorrecte, reste dans le champ, et passe au retour du réseau (#1610)", async ({
  page,
  depart,
  isMobile,
  context,
}) => {
  await ouvrirAVerifier(page, depart);
  await appuyer(page.getByRole("button", { name: "Saisir ma clé de récupération" }), isMobile);
  const cle = page.getByLabel("Clé de récupération ou phrase de sécurité");
  const verifier = page.getByRole("button", { name: "Vérifier cette session" });
  await cle.fill("EsTc clé de la démo");
  await context.setOffline(true);
  await appuyer(verifier, isMobile);
  await expect(page.getByRole("alert")).toContainText("Le serveur ne répond pas");
  await expect(page.getByRole("alert")).not.toContainText("incorrecte");
  await expect(cle).toHaveValue("EsTc clé de la démo");
  await context.setOffline(false);
  await appuyer(verifier, isMobile);
  await expect(appOuverte(page)).toBeVisible();
});

test("« Plus tard » ouvre l'app ; un message illisible ramène à la vérification", async ({
  page,
  depart,
  isMobile,
}) => {
  await ouvrirAVerifier(page, depart);
  await appuyer(page.getByRole("button", { name: "Plus tard" }), isMobile);
  await expect(appOuverte(page)).toBeVisible();
  if (isMobile) {
    await page
      .getByRole("region", { name: "Canaux" })
      .getByRole("button", { name: /^général(,|$)/ })
      .tap();
  }

  // Session non vérifiée : le message illisible propose la clé de récupération.
  const illisible = page.locator(".msg[data-id]").filter({ hasText: "la clé n’est pas encore disponible" });
  await expect(illisible).toBeVisible();
  await appuyer(illisible.getByRole("button", { name: "Saisir la clé de récupération" }), isMobile);

  const fenetre = page.getByRole("dialog", { name: "Vérifier cette session" });
  await expect(fenetre).toBeVisible();
  await expect.poll(() => focusDans(fenetre), "le focus entre dans la fenêtre").toBe(true);
  expect(await sansNom(fenetre)).toEqual([]);

  // « Plus tard » la referme, et la proposition reste.
  await appuyer(fenetre.getByRole("button", { name: "Plus tard" }), isMobile);
  await expect(fenetre).toBeHidden();
  await appuyer(illisible.getByRole("button", { name: "Saisir la clé de récupération" }), isMobile);

  await appuyer(fenetre.getByRole("button", { name: "Saisir ma clé de récupération" }), isMobile);
  const cle = fenetre.getByLabel("Clé de récupération ou phrase de sécurité");
  // Une clé refusée ici ne ferme pas l'app : la fenêtre le dit, et garde ce qui est tapé (#1610).
  await cle.fill("une clé qui n'est pas la bonne");
  await appuyer(fenetre.getByRole("button", { name: "Vérifier cette session" }), isMobile);
  await expect(fenetre.getByRole("alert")).toHaveText(CLE_REFUSEE);
  await expect(cle).toHaveValue("une clé qui n'est pas la bonne");
  await cle.fill("EsTc clé de la démo");
  await appuyer(fenetre.getByRole("button", { name: "Vérifier cette session" }), isMobile);
  await expect(fenetre).toBeHidden();
  // Session vérifiée : plus rien à proposer sur ce message.
  await expect(illisible.getByRole("button", { name: "Saisir la clé de récupération" })).toHaveCount(0);
});
