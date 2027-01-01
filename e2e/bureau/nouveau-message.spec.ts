// « Nouveau message » (#945), en mode démo : chercher une personne dans l'annuaire de Tchap.
// La conversation qui existe déjà s'ouvre ; sinon elle n'est créée qu'au premier message.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const canaux = (page: Page) => page.getByRole("navigation", { name: "Canaux" });
const titre = (page: Page) => page.getByRole("heading", { level: 1 });
const fenetre = (page: Page) => page.getByRole("dialog", { name: "Nouveau message" });
const recherche = (page: Page) => fenetre(page).getByRole("searchbox", { name: "Nom ou adresse e-mail" });
/** La ligne d'une personne trouvée. */
const ligne = (page: Page, nom: string) => fenetre(page).locator(".browse-row").filter({ hasText: nom });

async function nouveauMessage(page: Page) {
  await canaux(page).getByRole("button", { name: "Nouveau message", exact: true }).click();
  await expect(recherche(page)).toBeFocused();
}

test("une personne sans conversation : rien n'est créé avant le premier message (#945)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await nouveauMessage(page);
  // Sans recherche : les conversations récentes, à rouvrir.
  await expect(fenetre(page)).toContainText("Conversations récentes");
  await expect(ligne(page, "Karim Benali").getByRole("button", { name: "Ouvrir" })).toBeVisible();

  // Une lettre ne cherche pas ; deux, oui, sans tenir compte des accents ni de la casse.
  await recherche(page).fill("e");
  await expect(fenetre(page)).toContainText("Conversations récentes");
  await recherche(page).fill("ELODIE");
  await expect(fenetre(page).locator(".browse-row")).toHaveCount(1);
  await expect(ligne(page, "Élodie Fontaine").getByRole("button", { name: "Écrire" })).toBeVisible();
  await expect(fenetre(page)).not.toContainText("Conversations récentes");
  await recherche(page).fill("personne de ce nom");
  await expect(fenetre(page)).toContainText("Personne ne correspond dans l’annuaire Tchap.");
  await expect(fenetre(page).locator(".browse-row")).toHaveCount(0);

  await recherche(page).fill("camille");
  await ligne(page, "Camille Roux").getByRole("button", { name: "Écrire" }).click();
  await expect(fenetre(page)).toBeHidden();

  // L'écran de la conversation à venir : elle n'est pas encore dans la liste.
  await expect(titre(page)).toHaveText("Camille Roux");
  await expect(page.getByRole("main")).toContainText("Nouvelle conversation privée");
  await expect(page.getByRole("main")).toContainText("Votre premier message crée la conversation");
  await expect(canaux(page).getByRole("button", { name: "Camille Roux", exact: true })).toHaveCount(0);
  const saisie = page.getByRole("textbox", { name: "Message à Camille Roux" });
  await expect(saisie).toBeFocused();

  // Le premier message la crée : elle entre dans la liste, ouverte, avec ce message.
  await saisie.fill("Bonjour Camille, une question sur le dossier.");
  await saisie.press("Enter");
  await expect(canaux(page).getByRole("button", { name: "Camille Roux", exact: true })).toHaveCount(1);
  await expect(page.getByRole("main").locator(".msg[data-id]")).toHaveCount(1);
  await expect(page.getByRole("main").locator(".msg[data-id]")).toContainText("Bonjour Camille, une question sur le dossier.");
  await expect(page.getByRole("main")).not.toContainText("Nouvelle conversation privée");
  await expect(page.getByRole("textbox", { name: "Message dans Camille Roux" })).toBeVisible();

  // Désormais, « Nouveau message » la rouvre au lieu d'en créer une autre.
  await canaux(page).getByRole("button", { name: "café", exact: true }).click();
  await expect(titre(page)).toHaveText(/café/);
  await nouveauMessage(page);
  await recherche(page).fill("camille");
  await ligne(page, "Camille Roux").getByRole("button", { name: "Ouvrir" }).click();
  await expect(titre(page)).toHaveText("Camille Roux");
  await expect(page.getByRole("main").locator(".msg[data-id]")).toHaveCount(1);
  await expect(canaux(page).getByRole("button", { name: "Camille Roux", exact: true })).toHaveCount(1);
});

test("une conversation qui existe déjà s'ouvre ; Entrée choisit la première personne trouvée (#945)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  const avant = await canaux(page).getByRole("button", { name: "Karim Benali", exact: true }).count();
  expect(avant).toBe(1);
  await nouveauMessage(page);
  await recherche(page).fill("karim");
  await expect(ligne(page, "Karim Benali").getByRole("button", { name: "Ouvrir" })).toBeVisible();
  await recherche(page).press("Enter");
  await expect(fenetre(page)).toBeHidden();
  await expect(titre(page)).toHaveText("Karim Benali");
  // La conversation d'avant, où l'on écrit tout de suite : pas un écran de création.
  await expect(page.getByRole("textbox", { name: "Message dans Karim Benali" })).toBeFocused();
  await expect(page.getByRole("main")).not.toContainText("Nouvelle conversation privée");
  await expect(canaux(page).getByRole("button", { name: "Karim Benali", exact: true })).toHaveCount(1);
});

test("par adresse e-mail : un agent se contacte, une personne sans compte ne peut qu'être invitée (#945)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await nouveauMessage(page);

  // Une adresse sans compte Tchap : aucun bouton, et la marche à suivre.
  await recherche(page).fill("contact@prestataire.example");
  const externe = ligne(page, "contact@prestataire.example");
  await expect(externe).toContainText("EXT");
  await expect(externe).toContainText("Pas encore de compte Tchap : invitez cette personne dans un canal");
  await expect(externe.getByRole("button")).toHaveCount(0);
  // Entrée ne mène nulle part : la fenêtre reste.
  await recherche(page).press("Enter");
  await expect(fenetre(page)).toBeVisible();

  // L'adresse d'un agent : son compte est trouvé, on peut lui écrire.
  await recherche(page).fill("agent.fictif@exemple.gouv.fr");
  const agent = ligne(page, "agent.fictif@exemple.gouv.fr");
  await expect(agent).toContainText("Compte Tchap trouvé pour cette adresse");
  await agent.getByRole("button", { name: "Écrire" }).click();
  await expect(titre(page)).toHaveText("agent.fictif@exemple.gouv.fr");
  await expect(page.getByRole("main")).toContainText("Nouvelle conversation privée");
});

test("« Nouveau message… », dans le menu « Créer », ouvre la même fenêtre ; « Fermer » la ferme (#945)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await page.getByRole("button", { name: "Créer", exact: true }).click();
  await page.getByRole("menuitem", { name: "Nouveau message…" }).click();
  await expect(recherche(page)).toBeFocused();
  await expect(fenetre(page)).toContainText("Les conversations directes sont chiffrées.");
  await fenetre(page).getByRole("button", { name: "Fermer", exact: true }).last().click();
  await expect(fenetre(page)).toBeHidden();
});

test("plusieurs personnes : la fenêtre annonce le canal, propose leurs prénoms, puis le crée (#1777)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await nouveauMessage(page);
  // Au clavier : Entrée ajoute la première personne trouvée, dès qu'une autre est choisie.
  await ligne(page, "Karim Benali").getByRole("button", { name: "Ajouter Karim Benali" }).click();
  await expect(fenetre(page)).toContainText("Ajoutez une autre personne pour écrire à plusieurs.");
  await recherche(page).fill("camille");
  await expect(ligne(page, "Camille Roux")).toBeVisible();
  await recherche(page).press("Enter");
  await expect(recherche(page)).toHaveValue("");
  await expect(recherche(page)).toBeFocused();

  const choisies = fenetre(page).getByRole("list", { name: "Personnes choisies" });
  await expect(choisies.getByRole("listitem")).toHaveCount(2);
  await expect(fenetre(page)).toContainText("Alpaga crée donc un canal chiffré, sur invitation, avec ces 2 personnes.");
  const nom = fenetre(page).getByRole("textbox", { name: "Nom du canal" });
  await expect(nom).toHaveValue(/^Karim, Camille et /);

  // Une étiquette se retire au clavier : on revient à une seule personne, donc à une conversation directe.
  await choisies.getByRole("button", { name: "Retirer Camille Roux" }).press("Enter");
  await expect(recherche(page)).toBeFocused();
  await expect(nom).toBeHidden();
  await recherche(page).fill("camille");
  await expect(ligne(page, "Camille Roux")).toBeVisible();
  await recherche(page).press("Enter");

  await nom.fill("Question budget");
  await nom.press("Enter");
  await expect(fenetre(page)).toBeHidden();
  await expect(titre(page)).toHaveText(/Question budget/);
});

test("premier message commencé : le texte et la personne reviennent après un rechargement (#1655)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await nouveauMessage(page);
  await recherche(page).fill("camille");
  await ligne(page, "Camille Roux").getByRole("button", { name: "Écrire" }).click();
  const saisie = page.getByRole("textbox", { name: "Message à Camille Roux" });
  await saisie.fill("Bonjour Camille, à finir");
  const ranges = () => page.evaluate(() => sessionStorage.getItem("alpaga.demo.directDrafts") ?? "");
  await expect.poll(ranges).toContain("Bonjour Camille, à finir");

  await page.reload();
  await expect(page.getByRole("log", { name: "Messages qui arrivent" })).toBeAttached();
  await canaux(page).getByRole("button", { name: /^Brouillons/ }).click();
  const brouillon = page.getByRole("complementary", { name: "Brouillons" }).getByRole("listitem");
  await expect(brouillon).toHaveCount(1);
  await expect(brouillon).toContainText("Camille Roux · nouvelle conversation");
  await brouillon.getByRole("button", { name: /^Camille Roux/ }).click();
  await expect(titre(page)).toHaveText("Camille Roux");
  await expect(saisie).toHaveValue("Bonjour Camille, à finir");

  // Parti, il ne revient plus.
  await saisie.press("Enter");
  await expect(canaux(page).getByRole("button", { name: "Camille Roux", exact: true })).toHaveCount(1);
  await expect.poll(ranges).toBe("[]");
  await expect(brouillon).toHaveCount(0);
});
