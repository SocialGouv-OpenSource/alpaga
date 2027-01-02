// Onglets « Fils » et « Mentions » du téléphone (#985), en mode démo : ce que
// parcours.spec.ts ne joue pas. Dans « Fils », les fils qui ont de nouvelles réponses, et
// leur lecture ; dans « Mentions », les filtres, et un message trouvé dans un fil. Dans
// « Rechercher », les personnes trouvées qui restent en place (#1582).
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const onglets = (page: Page) => page.getByRole("navigation", { name: "Sections" });
const fil = (page: Page) => page.getByRole("complementary", { name: "Fil de discussion" });

test("onglet Fils : les fils aux nouvelles réponses en tête, marqués « Nouveau » ; ouvrir un fil le marque lu, et la pastille baisse (#985)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  const onglet = onglets(page).getByRole("button", { name: /^Fils/ });
  await expect(onglet).toHaveAccessibleName("Fils, 2 fils non lus");
  await onglet.tap();
  const fils = page.getByRole("region", { name: "Fils de discussion" });
  const cartes = fils.getByRole("listitem");
  // Deux fils où l'on a participé, dans l'équipe ouverte et dans une conversation privée (#1643).
  await expect(fils).toContainText("Vos fils dans l’équipe Direction du numérique");
  await expect(cartes).toHaveText([/^Sophie Martin, Luc Petit .*Nouveau/, /^#équipe-produit .*Nouveau/]);

  const produit = fils.getByRole("button", { name: /^#équipe-produit/ });
  await expect(produit).toContainText("3 réponses");
  await produit.tap();
  await expect(fil(page)).toContainText("tu peux relire la maquette avant jeudi ?");
  // Lu : il n'en reste qu'un de nouveau, et la pastille de l'onglet le dit.
  await expect(onglet).toHaveAccessibleName("Fils, 1 fil non lu");

  // Le fil s'est ouvert sur son canal : deux retours du système ramènent à l'onglet.
  await page.goBack();
  await expect(fil(page)).toBeHidden();
  await expect(page.getByRole("region", { name: "#équipe-produit", exact: true })).toBeVisible();
  await page.goBack();
  await expect(page.getByRole("region", { name: "#équipe-produit", exact: true })).toBeHidden();
  await expect(fils.getByRole("heading", { level: 1, name: "Fils de discussion" })).toBeVisible();
  await expect(produit).not.toContainText("Nouveau");
  await expect(fils.locator(".m-card.fresh")).toHaveCount(1);
  await expect(fils.locator(".m-card.fresh")).toContainText("Sophie Martin, Luc Petit");
});

test("« Suivre ce fil » le met dans l'onglet Fils sans y écrire ; « Ne plus suivre ce fil » l'en retire (#1789)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await page.getByRole("region", { name: "Canaux" }).getByRole("button", { name: /^incidents-prod/ }).tap();
  const canal = page.getByRole("region", { name: "#incidents-prod" });
  await canal.getByRole("button", { name: /^\d+ réponses?/ }).first().tap();
  const suivre = fil(page).getByRole("button", { name: "Suivre ce fil", exact: true });
  const nePlusSuivre = fil(page).getByRole("button", { name: "Ne plus suivre ce fil" });
  await expect(suivre).toHaveText("Suivre");
  // Un même bouton, qui change de nom : au moins 44 px de haut et de large, dans les deux états.
  const assezGrand = async (bouton: typeof suivre) => {
    const boite = await bouton.boundingBox();
    expect(Math.min(boite?.width ?? 0, boite?.height ?? 0)).toBeGreaterThanOrEqual(44);
  };
  await assezGrand(suivre);
  await suivre.tap();
  await expect(nePlusSuivre).toHaveText("Ne plus suivre");
  await expect(page.locator(".toast")).toContainText("dans l’onglet « Fils »");
  await assezGrand(nePlusSuivre);

  await page.goBack();
  await page.goBack();
  await onglets(page).getByRole("button", { name: /^Fils/ }).tap();
  const fils = page.getByRole("region", { name: "Fils de discussion" });
  const suivi = fils.getByRole("button", { name: /^#incidents-prod/ });
  await expect(suivi).toBeVisible();

  // Par la feuille du message qui a lancé le fil, en tête du fil ; une réponse ne la propose pas.
  await suivi.tap();
  const actions = async (rang: number) => {
    await fil(page).locator(".msg[data-event-id]").nth(rang).getByRole("button", { name: "Plus d’actions" }).focus();
    await page.keyboard.press("Enter");
    return page.getByRole("dialog", { name: "Actions du message" });
  };
  const reponse = await actions(1);
  await expect(reponse.getByRole("button", { name: "Copier le lien" })).toBeVisible();
  await expect(reponse.getByRole("button", { name: /suivre ce fil/i })).toHaveCount(0);
  await reponse.getByRole("button", { name: "Annuler" }).tap();
  await (await actions(0)).getByRole("button", { name: "Ne plus suivre ce fil" }).tap();
  await expect(suivre).toBeVisible();
  await page.goBack();
  await expect(fils.getByRole("heading", { level: 1 })).toBeVisible();
  await expect(suivi).toHaveCount(0);
});

test("onglet Fils : il suit l'équipe choisie sur l'accueil, et le bouton des équipes signale un fil qui attend ailleurs (#1643)", async ({
  page,
  depart,
}) => {
  const accueil = page.getByRole("region", { name: "Canaux" });
  const equipes = accueil.getByRole("button", { name: /^Équipes/ });
  const choisir = async (nom: RegExp) => {
    await equipes.tap();
    await page.getByRole("dialog", { name: "Équipes" }).getByRole("button", { name: nom }).tap();
    await expect(page.getByRole("dialog", { name: "Équipes" })).toBeHidden();
  };
  /** Ouvre le seul canal non lu d'une autre équipe, puis revient à la liste : il est lu. */
  const lire = async (canal: string) => {
    await accueil.getByRole("button", { name: `${canal}, non lu`, exact: true }).tap();
    await page.getByRole("region", { name: `#${canal}` }).getByRole("button", { name: "Retour aux canaux" }).tap();
    await expect(accueil.getByRole("button", { name: canal, exact: true })).toBeVisible();
  };
  await ouvrirDemo(page, depart);
  await expect(onglets(page).getByRole("button", { name: /^Fils/ })).toHaveAccessibleName("Fils, 2 fils non lus");
  await choisir(/^Communauté/);
  await lire("front-end");
  await choisir(/^Projet Atlas/);
  await lire("atlas-dev");
  await onglets(page).getByRole("button", { name: /^Fils/ }).tap();
  const fils = page.getByRole("region", { name: "Fils de discussion" });
  await expect(fils).toContainText("Vos fils dans l’équipe Projet Atlas");
  await expect(fils.getByRole("listitem")).toHaveText([/^#atlas-dev .*Nouveau/, /^Sophie Martin, Luc Petit .*Nouveau/]);

  // De retour dans la première équipe, plus aucun canal ne l'attend ailleurs : seul le fil compte.
  await onglets(page).getByRole("button", { name: /^Canaux/ }).tap();
  await choisir(/^Direction du numérique/);
  await expect(equipes).toHaveAccessibleName("Équipes, non lu dans les autres équipes");
  await equipes.tap();
  const tiroir = page.getByRole("dialog", { name: "Équipes" });
  await expect(tiroir.getByRole("button", { name: /^Projet Atlas/ })).toHaveAccessibleName("Projet Atlas, non lu");
  await expect(tiroir.getByRole("button", { name: /^Communauté/ })).not.toHaveAccessibleName(/non lu/);
  await tiroir.getByRole("button", { name: "Fermer" }).tap();

  // Tous les canaux lus, l'onglet « Canaux » garde son point, sans nombre, pour ce fil.
  await accueil.getByRole("heading", { level: 1 }).getByRole("button").tap();
  await page.getByRole("dialog", { name: "Options de l’équipe" }).getByRole("button", { name: "Tout marquer comme lu" }).tap();
  await page.getByRole("alertdialog").getByRole("button", { name: "Marquer comme lus" }).tap();
  await accueil.getByRole("button", { name: /^Marie Lefèvre/ }).tap();
  await page.getByRole("region", { name: "Marie Lefèvre" }).getByRole("button", { name: "Retour aux canaux" }).tap();
  await expect(accueil.getByRole("button", { name: /non lu|mention/ }).and(accueil.locator(".m-row"))).toHaveCount(0);
  const canaux = onglets(page).getByRole("button", { name: /^Canaux/ });
  await expect(canaux).toHaveAccessibleName("Canaux, messages non lus");
  await expect(canaux.locator(".m-tab-dot")).toBeVisible();
  await expect(canaux.locator(".m-tab-badge")).toHaveCount(0);

  // Le fil lu dans son équipe, le point s'éteint.
  await choisir(/^Projet Atlas/);
  await onglets(page).getByRole("button", { name: /^Fils/ }).tap();
  await fils.getByRole("button", { name: /^#atlas-dev/ }).tap();
  await expect(fil(page)).toContainText("Merci pour la relecture");
  await page.goBack();
  await page.goBack();
  await onglets(page).getByRole("button", { name: /^Canaux/ }).tap();
  await choisir(/^Direction du numérique/);
  await expect(canaux).toHaveAccessibleName("Canaux");
  await expect(canaux.locator(".m-tab-dot")).toHaveCount(0);
});

test("onglet Mentions : filtrées par auteur ; une mention dans un fil ouvre son canal et ce fil, et les filtres attendent au retour (#985)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await onglets(page).getByRole("button", { name: /^Mentions/ }).tap();
  const mentions = page.getByRole("complementary", { name: "Mentions" });
  const trouves = mentions.getByRole("list", { name: "Messages trouvés" }).getByRole("listitem");
  // « Mentions de moi » est allumé d'office : quatre messages citent le compte, ou tout le canal.
  await expect(mentions.getByRole("button", { name: "Mentions de moi" })).toHaveAttribute("aria-pressed", "true");
  await expect(trouves).toHaveCount(4);

  const auteur = mentions.getByRole("combobox", { name: "Messages de" });
  await auteur.selectOption("Karim Benali");
  await expect(trouves).toHaveCount(2);
  await expect(trouves.nth(0)).toContainText("incident clos, post-mortem demain 10 h.");
  await expect(trouves.nth(0)).toContainText("dans un fil");
  await expect(trouves.nth(1)).toContainText("tu nous fais le point");

  await trouves.nth(0).getByRole("button").tap();
  const canal = page.getByRole("region", { name: "#incidents-prod", exact: true });
  await expect(fil(page)).toContainText("incident clos, post-mortem demain 10 h.");
  await expect(fil(page)).toContainText("dans #incidents-prod");
  await expect(canal).toHaveAttribute("inert", "");

  await page.goBack();
  await expect(fil(page)).toBeHidden();
  await page.goBack();
  await expect(canal).toBeHidden();
  // L'onglet est resté tel qu'on l'a quitté.
  await expect(mentions.getByRole("heading", { level: 1, name: "Mentions" })).toBeVisible();
  await expect(auteur).toHaveValue(/.+/);
  await expect(trouves).toHaveCount(2);
});

test("onglet Rechercher : à la lettre suivante, la personne trouvée dans l'annuaire reste à sa place (#1582)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await onglets(page).getByRole("button", { name: /^Rechercher$/ }).tap();
  const panneau = page.getByRole("complementary", { name: "Recherche" });
  const champ = panneau.getByRole("searchbox");
  const antoine = panneau.getByRole("list", { name: "Personnes de l’annuaire Tchap" }).getByRole("button", { name: /Antoine Bernard/ });
  await champ.fill("anto");
  await expect(antoine).toBeVisible();
  const avant = await antoine.boundingBox();
  // Aussitôt la lettre tapée, avant la nouvelle réponse : la rangée n'est pas partie.
  await champ.fill("antoi");
  expect(await antoine.count()).toBe(1);
  expect(await antoine.boundingBox()).toEqual(avant);
  // Puis la réponse arrive : l'annuaire de la démo répond en 650 ms.
  await page.waitForTimeout(1_000);
  expect(await antoine.boundingBox()).toEqual(avant);
});
