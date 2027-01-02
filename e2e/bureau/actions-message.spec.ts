// Menu « Plus d'actions » d'un message, dans une vraie page (#938) : modifier un de ses
// messages (par le menu, ou par ↑ dans la zone de saisie vide), le supprimer après
// confirmation, copier son texte, copier son lien. En mode démo, où chacun de ces gestes
// passe par le moteur de démonstration comme par le vrai.
import type { Locator, Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const saisie = (page: Page) => page.getByRole("textbox", { name: /^Message dans / });
const message = (page: Page, texte: string) =>
  page.getByRole("main").locator(".msg[data-id]").filter({ hasText: texte }).first();
const actions = (page: Page) => page.getByRole("menu", { name: "Actions du message" });
/** La zone de saisie posée sur le message pendant sa modification. */
const modification = (page: Page) => page.getByRole("main").getByRole("textbox", { name: "Modifier le message" });

/** Envoie `texte` ; `affiche` : ce qu'on en lit une fois mis en forme, s'il diffère. */
async function envoyer(page: Page, texte: string, affiche = texte) {
  await saisie(page).fill(texte);
  await saisie(page).press("Enter");
  await expect(message(page, affiche)).toBeVisible();
  await expect(saisie(page)).toHaveValue("");
}

async function ouvrirActions(page: Page, texte: string) {
  await message(page, texte).hover();
  await message(page, texte).getByRole("button", { name: "Plus d’actions" }).click();
  await expect(actions(page)).toBeVisible();
}

/**
 * Retient dans la page ce que l'app copie, avant de le laisser partir au presse-papiers :
 * WebKit ne laisse pas un essai relire le presse-papiers, Chromium si.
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

test("« Modifier » : le texte revient sur le message, Entrée l'enregistre, « (modifié) » le dit (#938)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await envoyer(page, "Réunion à 14 h, salle B.");

  await ouvrirActions(page, "Réunion à 14 h");
  await actions(page).getByRole("menuitem", { name: "Modifier" }).click();
  // La modification se fait sur place : sa zone de saisie prend le focus, avec le texte du message.
  await expect(modification(page)).toBeFocused();
  await expect(modification(page)).toHaveValue("Réunion à 14 h, salle B.");
  await expect(message(page, "Entrée pour enregistrer")).toBeVisible();

  await modification(page).fill("Réunion à 15 h, salle B.");
  await modification(page).press("Enter");
  await expect(modification(page)).toHaveCount(0);
  const modifie = message(page, "Réunion à 15 h, salle B.");
  await expect(modifie).toBeVisible();
  await expect(modifie.locator(".msg-meta")).toContainText("(modifié)");
  await expect(page.getByRole("main")).not.toContainText("Réunion à 14 h");
  // Un seul message, pas un second : le texte a été remplacé.
  await expect(page.getByRole("main").locator(".msg[data-id]").filter({ hasText: "salle B." })).toHaveCount(1);
  // Le focus retourne à la zone de saisie du canal, prête pour la suite.
  await expect(saisie(page)).toBeFocused();
});

test("« Modifier » : un texte inchangé, ou « Annuler », ne marque pas le message (#938)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await envoyer(page, "Compte rendu envoyé.");

  await ouvrirActions(page, "Compte rendu envoyé.");
  await actions(page).getByRole("menuitem", { name: "Modifier" }).click();
  await expect(modification(page)).toBeFocused();
  await modification(page).press("Enter");
  await expect(modification(page)).toHaveCount(0);
  await expect(message(page, "Compte rendu envoyé.").locator(".msg-meta")).not.toContainText("(modifié)");

  await ouvrirActions(page, "Compte rendu envoyé.");
  await actions(page).getByRole("menuitem", { name: "Modifier" }).click();
  await modification(page).fill("Un texte abandonné");
  // Un texte vidé ne s'enregistre pas : la suppression a sa propre confirmation.
  const enregistrer = message(page, "Entrée pour enregistrer").getByRole("button", { name: "Enregistrer" });
  await expect(enregistrer).toBeEnabled();
  await modification(page).fill("");
  await expect(enregistrer).toBeDisabled();
  await modification(page).fill("Un texte abandonné");
  await message(page, "Entrée pour enregistrer").getByRole("button", { name: "Annuler" }).click();
  await expect(modification(page)).toHaveCount(0);
  await expect(message(page, "Compte rendu envoyé.")).toBeVisible();
  await expect(message(page, "Compte rendu envoyé.").locator(".msg-meta")).not.toContainText("(modifié)");
  await expect(page.getByRole("main")).not.toContainText("Un texte abandonné");
});

test("le message d'un autre ne se modifie pas (#938)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await ouvrirActions(page, "tu nous fais le point");
  await expect(actions(page).getByRole("menuitem", { name: "Copier le texte" })).toBeVisible();
  await expect(actions(page).getByRole("menuitem", { name: "Modifier" })).toHaveCount(0);
  // ↑ ne le propose pas non plus : sans message de soi dans le canal, rien ne se modifie.
  await page.keyboard.press("Escape");
  await expect(actions(page)).toBeHidden();
  await saisie(page).press("ArrowUp");
  await expect(modification(page)).toHaveCount(0);
});

test("↑ dans la zone de saisie vide : son dernier message se modifie ; Échap annule (#938)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await envoyer(page, "Premier message.");
  await envoyer(page, "Second message.");

  // Avec du texte dans la zone de saisie, ↑ déplace le curseur : rien ne se modifie.
  await saisie(page).fill("Un brouillon");
  await saisie(page).press("ArrowUp");
  await expect(modification(page)).toHaveCount(0);
  await saisie(page).fill("");

  await saisie(page).press("ArrowUp");
  await expect(modification(page)).toBeFocused();
  // Le dernier des siens, pas le dernier du canal ni le premier envoyé.
  await expect(modification(page)).toHaveValue("Second message.");

  await modification(page).fill("Second message, corrigé.");
  await modification(page).press("Escape");
  await expect(modification(page)).toHaveCount(0);
  await expect(message(page, "Second message.")).toBeVisible();
  await expect(page.getByRole("main")).not.toContainText("corrigé");
  await expect(message(page, "Second message.")).not.toContainText("(modifié)");
  await expect(saisie(page)).toBeFocused();

  // Repris par ↑, puis enregistré par Entrée.
  await saisie(page).press("ArrowUp");
  await expect(modification(page)).toHaveValue("Second message.");
  await modification(page).fill("Second message, corrigé.");
  await modification(page).press("Enter");
  await expect(message(page, "Second message, corrigé.")).toBeVisible();
  await expect(message(page, "Premier message.")).toBeVisible();
});

test("un message regroupé avec le précédent dit aussi qu'il a été modifié (#938)", async ({ page, depart }) => {
  // Sans nom ni heure au-dessus de lui, « (modifié) » suit son texte (#975).
  await ouvrirDemo(page, depart);
  await envoyer(page, "Premier message.");
  await envoyer(page, "Second message.");
  // Envoyé juste après le premier, le second n'a ni nom ni heure au-dessus de lui.
  await expect(message(page, "Second message.").locator(".msg-meta")).toHaveCount(0);

  await saisie(page).press("ArrowUp");
  await modification(page).fill("Second message, corrigé.");
  await modification(page).press("Enter");
  const second = message(page, "Second message, corrigé.");
  await expect(second).toContainText("(modifié)");
  // Au lecteur d'écran aussi : l'auteur, l'heure, « (modifié) », puis le texte.
  await expect(second).toHaveAccessibleName(/\d\d:\d\d \(modifié\) Second message, corrigé\.$/);
  // Comme au-dessus d'un message seul, un clic montre ses versions (#965).
  await second.getByRole("button", { name: "(modifié)" }).click();
  await expect(page.getByRole("dialog", { name: "Historique des modifications" }).getByRole("listitem")).toHaveCount(2);
  await page.keyboard.press("Escape");
  // Le premier, lui, n'a pas changé.
  await expect(message(page, "Premier message.")).not.toContainText("(modifié)");
});

test("« Supprimer » : la confirmation cite le message ; « Annuler » le garde, « Supprimer » le remplace (#938)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await envoyer(page, "Message envoyé trop vite.");
  const lignes = page.getByRole("main").locator(".msg[data-id]");
  const avant = await lignes.count();

  await ouvrirActions(page, "Message envoyé trop vite.");
  await actions(page).getByRole("menuitem", { name: "Supprimer" }).click();
  const confirmation = page.getByRole("alertdialog", { name: "Supprimer le message ?" });
  await expect(confirmation).toBeVisible();
  await expect(confirmation).toHaveAccessibleDescription(/remplacé par «\sMessage supprimé\s» pour tous les membres/);
  await expect(confirmation.locator(".confirm-quote")).toContainText("Message envoyé trop vite.");
  // Le focus est sur le choix sans risque.
  await expect(confirmation.getByRole("button", { name: "Annuler" })).toBeFocused();
  await confirmation.getByRole("button", { name: "Annuler" }).click();
  await expect(confirmation).toBeHidden();
  await expect(message(page, "Message envoyé trop vite.")).toBeVisible();

  await ouvrirActions(page, "Message envoyé trop vite.");
  await actions(page).getByRole("menuitem", { name: "Supprimer" }).click();
  await confirmation.getByRole("button", { name: "Supprimer", exact: true }).click();
  await expect(confirmation).toBeHidden();
  await expect(page.getByRole("main")).not.toContainText("Message envoyé trop vite.");
  // Le message reste à sa place, remplacé : la conversation ne se referme pas sur lui.
  const supprime = lignes.last();
  await expect(supprime).toContainText("Message supprimé");
  await expect(lignes).toHaveCount(avant);
  // Un message supprimé n'a plus d'actions.
  await supprime.hover();
  await expect(supprime.getByRole("button", { name: "Plus d’actions" })).toHaveCount(0);
});

test("« Supprimer » au clavier : le focus reste sur le message, lu « Message supprimé », dans un canal comme dans un fil (#1917)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  const supprimer = async (ligne: Locator) => {
    await ligne.focus();
    await ligne.getByRole("button", { name: "Plus d’actions" }).focus();
    await page.keyboard.press("Enter");
    await actions(page).getByRole("menuitem", { name: "Supprimer" }).focus();
    await page.keyboard.press("Enter");
    const confirmation = page.getByRole("alertdialog", { name: "Supprimer le message ?" });
    await confirmation.getByRole("button", { name: "Supprimer", exact: true }).focus();
    await page.keyboard.press("Enter");
    await expect(confirmation).toBeHidden();
  };

  await envoyer(page, "Parti trop vite.");
  await supprimer(message(page, "Parti trop vite."));
  const dernier = page.getByRole("main").locator(".msg[data-id]").last();
  await expect(dernier).toBeFocused();
  // Ce que le lecteur d'écran lit en y arrivant.
  await expect(dernier).toHaveAccessibleName(/Message supprimé/);
  // On repart de là : ↑ va au message d'avant.
  await page.keyboard.press("ArrowUp");
  await expect(page.getByRole("main").locator(".msg[data-id]").nth(-2)).toBeFocused();

  const voisin = message(page, "tu nous fais le point");
  await voisin.hover();
  await voisin.getByRole("button", { name: "Répondre dans le fil" }).click();
  const fil = page.getByRole("complementary", { name: "Fil de discussion" });
  const reponse = fil.getByRole("textbox", { name: "Répondre dans le fil" });
  await reponse.fill("Réponse partie trop vite.");
  await reponse.press("Enter");
  const envoyee = fil.locator(".msg[data-id]").filter({ hasText: "Réponse partie trop vite." });
  await expect(envoyee).toBeVisible();
  await supprimer(envoyee);
  await expect(fil.locator(".msg[data-id]").last()).toBeFocused();
  await expect(fil.locator(".msg[data-id]").last()).toHaveAccessibleName(/Message supprimé/);
});

test("administrateur du canal : supprimer le message d'un autre, la confirmation dit de qui (#938)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await ouvrirActions(page, "tu nous fais le point");
  await actions(page).getByRole("menuitem", { name: "Supprimer" }).click();
  const confirmation = page.getByRole("alertdialog", { name: "Supprimer le message de Karim Benali ?" });
  await expect(confirmation.locator(".confirm-quote")).toContainText("tu nous fais le point");
  await confirmation.getByRole("button", { name: "Supprimer", exact: true }).click();
  await expect(confirmation).toBeHidden();
  await expect(page.getByRole("main")).not.toContainText("tu nous fais le point");
  await expect(page.getByRole("main").locator(".msg[data-id]").last()).toContainText("Message supprimé");
});

test("« Copier le texte » copie le message tel qu'il a été écrit, et le confirme (#938)", async ({
  page,
  depart,
  browserName,
  context,
}) => {
  await noterLesCopies(page);
  await ouvrirDemo(page, depart);
  if (browserName === "chromium") await context.grantPermissions(["clipboard-read", "clipboard-write"]);
  const TEXTE = "Rendez-vous **jeudi** à 9 h : salle 4, 2ᵉ étage.";
  await envoyer(page, TEXTE, "Rendez-vous jeudi à 9 h");

  await ouvrirActions(page, "Rendez-vous");
  await actions(page).getByRole("menuitem", { name: "Copier le texte" }).click();
  await expect(actions(page)).toBeHidden();
  await expect(page.locator(".toast")).toHaveText("Texte copié.");
  // Le texte écrit, avec son Markdown : collé ailleurs, il garde sa mise en forme.
  expect(await copies(page)).toEqual([TEXTE]);
  if (browserName === "chromium") expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(TEXTE);
});

test("« Copier le lien » copie le lien du message, pas celui du canal (#938)", async ({
  page,
  depart,
  browserName,
  context,
}) => {
  await noterLesCopies(page);
  await ouvrirDemo(page, depart);
  if (browserName === "chromium") await context.grantPermissions(["clipboard-read", "clipboard-write"]);
  await envoyer(page, "La décision est ici.");
  const id = await message(page, "La décision est ici.").getAttribute("data-id");
  expect(id).toBeTruthy();

  await ouvrirActions(page, "La décision est ici.");
  await actions(page).getByRole("menuitem", { name: "Copier le lien" }).click();
  await expect(page.locator(".toast")).toHaveText(
    "Lien du message copié : collé dans un document, il ouvre le message dans Tchap.",
  );
  const [lien, ...autres] = await copies(page);
  expect(autres).toEqual([]);
  // Le lien du canal, puis l'identifiant du message : c'est lui que Tchap ouvrira.
  const forme = /^https:\/\/matrix\.to\/#\/([^/?]+)\/(\$[^/?]+)\?via=/.exec(lien);
  expect(forme, `lien copié : ${lien}`).not.toBeNull();
  expect(forme?.[2]).toBe(`$${id}`);
  if (browserName === "chromium") expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(lien);
});
