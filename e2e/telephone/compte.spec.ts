// Onglet « Compte » du téléphone (#985), en mode démo : « Mon compte » et la sortie de la
// session n'y avaient aucun essai ; « Apparence » a le sien (parcours.spec.ts), « Messages
// enregistrés » aussi (actions-message.spec.ts), « Ne pas déranger » a le sien ici (#959), « Brouillons » plus bas (#960).
// En démo, « Se déconnecter » s'appelle « Quitter la démo », et rend l'écran de connexion comme une
// vraie déconnexion.
import type { Page } from "@playwright/test";
import { expect, guetter, ouvrirDemo, test } from "../outils";

const onglets = (page: Page) => page.getByRole("navigation", { name: "Sections" });
const compte = (page: Page) => page.getByRole("region", { name: "Compte" });
const monCompte = (page: Page) => page.getByRole("dialog", { name: "Mon compte" });

async function ouvrirMonCompte(page: Page) {
  await compte(page).getByRole("button", { name: "Mon compte" }).tap();
  // Le compte se lit dans le moteur : la fenêtre attend sa réponse.
  await expect(monCompte(page).getByRole("heading", { level: 3, name: "Annuaire" })).toBeVisible();
  return monCompte(page);
}

/**
 * Retient dans la page ce que l'app copie, avant de le laisser partir au presse-papiers :
 * WebKit ne laisse pas un essai relire le presse-papiers.
 */
async function noterLesCopies(page: Page) {
  await page.addInitScript(() => {
    const w = window as unknown as { __copies: string[] };
    w.__copies = [];
    const presse = navigator.clipboard;
    if (!presse) return;
    const ecrire = presse.writeText.bind(presse);
    presse.writeText = (texte: string) => {
      w.__copies.push(texte);
      return ecrire(texte);
    };
  });
}
const copies = (page: Page) => page.evaluate(() => (window as unknown as { __copies: string[] }).__copies);

test("l'onglet Compte : qui est connecté, puis ses réglages et la sortie, en trois groupes (#985)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const onglet = onglets(page).getByRole("button", { name: /^Compte/ });
  await onglet.tap();
  await expect(onglet).toHaveAttribute("aria-current", "page");
  await expect(compte(page).getByRole("heading", { level: 1, name: "Compte" })).toBeVisible();
  await expect(compte(page).locator(".m-profile")).toContainText("Vous");
  await expect(compte(page).locator(".m-profile")).toContainText("Mode démo : données fictives");
  await expect(compte(page).getByRole("button")).toHaveText([
    "Mon compte",
    "Notifications",
    "Ne pas déranger",
    "Apparence",
    "Messages enregistrés",
    "Brouillons",
    "Rappels",
    "À propos d’Alpaga",
    "Quitter la démo",
  ]);
});

test("« Ne pas déranger » : la durée au choix, l'heure de fin dite, puis l'arrêt (#959)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await onglets(page).getByRole("button", { name: /^Compte/ }).tap();
  await compte(page).getByRole("button", { name: "Ne pas déranger" }).tap();
  const fenetre = page.getByRole("dialog", { name: "Ne pas déranger" });
  await fenetre.getByRole("button", { name: "1 heure" }).tap();
  await expect(fenetre).toBeHidden();
  // L'heure de fin est dite, et la ligne devient l'arrêt, comme dans le menu du compte du bureau.
  await expect(page.locator(".toast")).toContainText(/Ne pas déranger jusqu’à (demain )?\d\d:\d\d\./);
  await compte(page).getByRole("button", { name: "Arrêter « Ne pas déranger »" }).tap();
  await expect(compte(page).getByRole("button", { name: "Ne pas déranger" })).toBeVisible();
});

test("« Brouillons » : les messages commencés, et en toucher un rouvre son canal ou son fil (#960)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  // Un brouillon dans #général, puis un autre dans le fil de #équipe-produit.
  await page
    .getByRole("region", { name: "Canaux" })
    .getByRole("button", { name: /^général(,|$)/ })
    .tap();
  const canal = page.getByRole("region", { name: "#général", exact: true });
  await canal.getByRole("textbox", { name: "Message dans #général" }).fill("Brouillon à reprendre");
  await canal.getByRole("button", { name: "Retour aux canaux" }).tap();
  await expect(canal).toBeHidden();

  await onglets(page).getByRole("button", { name: /^Fils/ }).tap();
  const fils = page.getByRole("region", { name: "Fils de discussion" });
  await fils.getByRole("button", { name: /^#équipe-produit/ }).tap();
  const fil = page.getByRole("complementary", { name: "Fil de discussion" });
  const equipe = page.getByRole("region", { name: "#équipe-produit", exact: true });
  await fil.getByRole("textbox", { name: "Répondre dans le fil" }).fill("Brouillon dans le fil");
  await fil.getByRole("button", { name: "Fermer le panneau" }).tap();
  await expect(fil).toBeHidden();
  // Le canal du fil reste ouvert dessous : le refermer, pour retrouver les onglets.
  await equipe.getByRole("button", { name: "Retour aux canaux" }).tap();
  await expect(equipe).toBeHidden();

  // La rangée compte les deux ; la vue du bureau les liste, du plus récent au plus ancien.
  await onglets(page).getByRole("button", { name: /^Compte/ }).tap();
  await compte(page).getByRole("button", { name: "Brouillons (2)" }).tap();
  const brouillons = page.getByRole("complementary", { name: "Brouillons" });
  await expect(brouillons).toContainText("Messages commencés, pas encore envoyés");
  await expect(brouillons.getByRole("listitem")).toHaveCount(2);
  await expect(brouillons.getByRole("listitem").nth(0)).toContainText("#équipe-produit");
  await expect(brouillons.getByRole("listitem").nth(0)).toContainText("dans un fil");
  await expect(brouillons.getByRole("listitem").nth(1)).toContainText("#général");

  // Toucher le brouillon d'un fil : la vue s'efface, le fil ouvre sa zone de saisie.
  await brouillons.getByRole("button", { name: /^#équipe-produit/ }).tap();
  await expect(brouillons).toBeHidden();
  await expect(fil.getByRole("textbox", { name: "Répondre dans le fil" })).toHaveValue("Brouillon dans le fil");
  await fil.getByRole("button", { name: "Fermer le panneau" }).tap();
  await expect(fil).toBeHidden();
  await equipe.getByRole("button", { name: "Retour aux canaux" }).tap();
  await expect(equipe).toBeHidden();

  // Puis celui de #général : le canal s'ouvre, avec son brouillon dans la zone de saisie.
  await compte(page).getByRole("button", { name: "Brouillons (2)" }).tap();
  await brouillons.getByRole("button", { name: /^#général/ }).tap();
  await expect(brouillons).toBeHidden();
  await expect(canal).toBeVisible();
  await expect(canal.getByRole("textbox", { name: "Message dans #général" })).toHaveValue("Brouillon à reprendre");
});

test("« Mon compte » : l'identifiant se copie, la liste rouge se coche et tient ; le retour du système ferme (#985)", async ({
  page,
  depart,
}) => {
  await noterLesCopies(page);
  await ouvrirDemo(page, depart);
  await onglets(page).getByRole("button", { name: /^Compte/ }).tap();
  const fenetre = await ouvrirMonCompte(page);
  await expect(fenetre).toContainText("@vous:demo");
  await expect(fenetre).toContainText("Nom tiré de votre adresse e-mail par Tchap, non modifiable.");

  await fenetre.getByRole("button", { name: "Copier l’identifiant" }).tap();
  await expect.poll(() => copies(page)).toEqual(["@vous:demo"]);

  const listeRouge = fenetre.getByRole("checkbox", { name: /^Liste rouge/ });
  await expect(listeRouge).not.toBeChecked();
  await listeRouge.check();
  await expect(listeRouge).toBeChecked();
  await expect(listeRouge).toBeEnabled();

  // Le retour du système ferme la fenêtre, pas l'onglet.
  await page.goBack();
  await expect(fenetre).toBeHidden();
  await expect(compte(page).getByRole("heading", { level: 1, name: "Compte" })).toBeVisible();
  // Rouverte, la fenêtre relit le compte : le choix est resté.
  await expect((await ouvrirMonCompte(page)).getByRole("checkbox", { name: /^Liste rouge/ })).toBeChecked();
  await monCompte(page).getByRole("button", { name: "Terminé" }).tap();
  await expect(monCompte(page)).toBeHidden();
});

test("« Mon compte » : la signature mail se voit avant d'être copiée, avec le lien vers son compte (#985)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await onglets(page).getByRole("button", { name: /^Compte/ }).tap();
  const fenetre = await ouvrirMonCompte(page);
  await expect(fenetre.getByRole("heading", { level: 3, name: "Signature mail" })).toBeVisible();
  // L'aperçu est un groupe qui porte son nom, et son tableau n'est là que pour la mise
  // en page : le lecteur d'écran ne l'annonce pas comme un tableau de données (#1473).
  const apercu = fenetre.getByRole("group", { name: "Aperçu de la signature" });
  await expect(apercu).toBeVisible();
  await expect(apercu.locator("table")).toHaveAttribute("role", "presentation");
  const lien = fenetre.getByRole("link", { name: "Me contacter sur Tchap" });
  await expect(lien).toHaveAttribute("href", "https://matrix.to/#/@vous:demo");
  const copier = fenetre.getByRole("button", { name: "Copier la signature" });
  const noms = await guetter(copier);
  await copier.tap();
  await expect.poll(noms).toContain("Signature copiée ✓");
});

test("« Quitter la démo » : la session se ferme sur l'écran de connexion, d'où « Mode démo » ramène (#985)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await onglets(page).getByRole("button", { name: /^Compte/ }).tap();
  await compte(page).getByRole("button", { name: "Quitter la démo" }).tap();
  await expect(page.getByRole("heading", { level: 1, name: "Connexion" })).toBeVisible();
  // Plus rien de la session à l'écran : ni onglets, ni liste des canaux.
  await expect(onglets(page)).toHaveCount(0);
  await expect(page.getByRole("region", { name: "Canaux" })).toHaveCount(0);
  await expect(page.getByRole("combobox", { name: "Votre serveur Tchap" })).toBeVisible();

  // « Mode démo » rouvre une session : les onglets reviennent, avec leurs non-lus de départ.
  await page.getByRole("button", { name: "Mode démo" }).tap();
  await expect(page.getByRole("heading", { level: 1, name: "Connexion" })).toHaveCount(0);
  await expect(onglets(page).getByRole("button", { name: /^Mentions/ })).toHaveAccessibleName("Mentions, 4 non lues");
});

test("après une déconnexion, une nouvelle session s'ouvre sur la liste des canaux (#985)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await onglets(page).getByRole("button", { name: /^Compte/ }).tap();
  await compte(page).getByRole("button", { name: "Quitter la démo" }).tap();
  await page.getByRole("button", { name: "Mode démo" }).tap();
  await expect(onglets(page).getByRole("button", { name: /^Canaux/ })).toHaveAttribute("aria-current", "page");
  await expect(page.getByRole("region", { name: "Canaux" }).getByRole("heading", { level: 1 })).toContainText(
    "Direction du numérique",
  );
  // Le bouton Retour repart de zéro aussi : un seul retour referme l'onglet ouvert ensuite.
  await onglets(page).getByRole("button", { name: /^Compte/ }).tap();
  await expect(compte(page)).toBeVisible();
  await page.goBack();
  await expect(onglets(page).getByRole("button", { name: /^Canaux/ })).toHaveAttribute("aria-current", "page");
});
