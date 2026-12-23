// Actions d'un message au téléphone (#985), en mode démo : la feuille « Actions du message »
// s'ouvre par un appui long, ou par le bouton « Plus d'actions » qui suit le texte, pour un
// lecteur d'écran ou un clavier. Copier le texte, enregistrer, modifier, supprimer et
// transférer n'y avaient aucun essai. Au téléphone, la modification se fait dans la zone de
// saisie du bas, pas sur le message comme au bureau.
import type { Locator, Page } from "@playwright/test";
import { appuiLong, expect, ouvrirDemo, test } from "../outils";

const ecranCanaux = (page: Page) => page.getByRole("region", { name: "Canaux" });
const onglets = (page: Page) => page.getByRole("navigation", { name: "Sections" });
const feuille = (page: Page) => page.getByRole("dialog", { name: "Actions du message" });
const lignes = (canal: Locator) => canal.locator(".msg[data-id]");
const message = (canal: Locator, texte: string) => lignes(canal).filter({ hasText: texte }).first();

async function ouvrirCanal(page: Page, nom: string) {
  await ecranCanaux(page).getByRole("button", { name: new RegExp(`^${nom}(,|$)`) }).tap();
  const canal = page.getByRole("region", { name: `#${nom}`, exact: true });
  await expect(canal).toBeVisible();
  return canal;
}

/** Écrit dans la zone de saisie du canal, puis touche « Envoyer » ; `affiche` : ce qu'on en lit. */
async function envoyer(canal: Locator, texte: string, affiche = texte) {
  const saisie = canal.getByRole("textbox", { name: /^Message dans / });
  await saisie.fill(texte);
  await canal.getByRole("button", { name: "Envoyer" }).tap();
  await expect(message(canal, affiche)).toBeVisible();
  await expect(saisie).toHaveValue("");
  return message(canal, affiche);
}

/** La feuille par un appui long sur le message, une fois l'écran immobile (#727). */
async function parAppuiLong(page: Page, cible: Locator) {
  await appuiLong(page, cible, { x: 30, y: 10 });
  await expect(feuille(page)).toBeVisible();
  await page.mouse.up();
  return feuille(page);
}

/** La feuille par « Plus d'actions », comme avec un lecteur d'écran ou un clavier. */
async function parBouton(page: Page, cible: Locator) {
  await cible.getByRole("button", { name: "Plus d’actions" }).focus();
  await page.keyboard.press("Enter");
  await expect(feuille(page)).toBeVisible();
  return feuille(page);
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

test("appui long, « Copier le texte » : le message part au presse-papiers tel qu'il a été écrit (#985)", async ({
  page,
  depart,
}) => {
  await noterLesCopies(page);
  await ouvrirDemo(page, depart);
  const canal = await ouvrirCanal(page, "général");
  const TEXTE = "Rendez-vous **jeudi** à 9 h : salle 4.";
  const envoye = await envoyer(canal, TEXTE, "Rendez-vous jeudi à 9 h");

  const actions = await parAppuiLong(page, envoye);
  // La feuille rappelle de quel message il s'agit.
  await expect(actions.locator(".m-sheet-preview")).toContainText("Rendez-vous");
  await actions.getByRole("button", { name: "Copier le texte" }).tap();
  await expect(actions).toBeHidden();
  // Le texte écrit, avec son Markdown : collé ailleurs, il garde sa mise en forme.
  await expect.poll(() => copies(page)).toEqual([TEXTE]);
  // Android 13 et plus confirme lui-même chaque copie : Alpaga n'ajoute pas la sienne.
  const systemeConfirme = await page.evaluate(
    () => Number(/Android (\d+)/.exec(navigator.userAgent)?.[1] ?? 0) >= 13,
  );
  if (systemeConfirme) await expect(page.locator(".toast")).toHaveCount(0);
  else await expect(page.locator(".toast")).toHaveText("Texte copié.");
});

test("« Plus d'actions », « Enregistrer » : le message est marqué, compté dans l'onglet Compte, puis retiré de « Messages enregistrés » (#985)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  const canal = await ouvrirCanal(page, "général");
  const cible = message(canal, "tu nous fais le point");

  await (await parBouton(page, cible)).getByRole("button", { name: "Enregistrer", exact: true }).tap();
  await expect(feuille(page)).toBeHidden();
  await expect(cible).toContainText("Enregistré");
  // La feuille propose maintenant de le retirer ; « Annuler » la referme sans rien changer.
  const actions = await parBouton(page, cible);
  await expect(actions.getByRole("button", { name: "Retirer des enregistrés" })).toBeVisible();
  await expect(actions.getByRole("button", { name: "Enregistrer", exact: true })).toHaveCount(0);
  await actions.getByRole("button", { name: "Annuler" }).tap();
  await expect(actions).toBeHidden();
  await expect(cible).toContainText("Enregistré");

  await canal.getByRole("button", { name: "Retour aux canaux" }).tap();
  await expect(canal).toBeHidden();
  await onglets(page).getByRole("button", { name: /^Compte/ }).tap();
  const compte = page.getByRole("region", { name: "Compte" });
  await compte.getByRole("button", { name: "Messages enregistrés (1)" }).tap();
  const enregistres = page.getByRole("complementary", { name: "Messages enregistrés" });
  await expect(enregistres.getByRole("listitem")).toHaveCount(1);
  await expect(enregistres.getByRole("listitem")).toContainText("#général");
  await expect(enregistres.getByRole("listitem")).toContainText("tu nous fais le point");

  await enregistres.getByRole("button", { name: "Retirer des enregistrés" }).tap();
  await expect(enregistres.getByRole("listitem")).toHaveCount(0);
  await enregistres.getByRole("button", { name: "Fermer le panneau" }).tap();
  await expect(enregistres).toBeHidden();
  await expect(compte.getByRole("button", { name: "Messages enregistrés", exact: true })).toBeVisible();
});

test("« Répondre en citant » : le message cité n'a plus ses marques de mise en forme (#1130)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const canal = await ouvrirCanal(page, "général");
  const envoye = await envoyer(canal, "**Réunion** à _10 h_, `salle_b`", "Réunion à 10 h, salle_b");
  await (await parAppuiLong(page, envoye)).getByRole("button", { name: "Répondre en citant" }).tap();
  await expect(feuille(page)).toBeHidden();
  await expect(canal.locator(".composer-context .ellipsis")).toHaveText("Réunion à 10 h, salle_b");
  const reponse = await envoyer(canal, "J’y serai.");
  await expect(reponse.locator(".msg-reply-text")).toHaveText("Réunion à 10 h, salle_b");
});

test("« Modifier » : le texte revient dans la zone de saisie, « Enregistrer » le remplace, « Annuler la modification » le laisse (#985)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  const canal = await ouvrirCanal(page, "général");
  const envoye = await envoyer(canal, "Réunion à 14 h, salle B.");
  const saisie = canal.getByRole("textbox", { name: /^Message dans / });
  const modification = canal.getByRole("textbox", { name: "Modifier le message" });

  await (await parAppuiLong(page, envoye)).getByRole("button", { name: "Modifier" }).tap();
  await expect(feuille(page)).toBeHidden();
  // La zone de saisie du bas devient celle de la modification, et cite le message.
  await expect(modification).toHaveValue("Réunion à 14 h, salle B.");
  await expect(saisie).toHaveCount(0);
  await expect(canal.locator(".composer-context")).toContainText("Modifier le message");
  await expect(canal.locator(".composer-context")).toContainText("Réunion à 14 h, salle B.");
  // On ne joint pas de fichier à une modification.
  await expect(canal.getByRole("button", { name: "Joindre un fichier" })).toHaveCount(0);

  await modification.fill("Réunion à 15 h, salle B.");
  await canal.getByRole("button", { name: "Enregistrer", exact: true }).tap();
  await expect(modification).toHaveCount(0);
  await expect(saisie).toHaveValue("");
  const modifie = message(canal, "Réunion à 15 h, salle B.");
  await expect(modifie).toContainText("(modifié)");
  await expect(canal).not.toContainText("Réunion à 14 h");
  // Un seul message, pas un second : le texte a été remplacé.
  await expect(lignes(canal).filter({ hasText: "salle B." })).toHaveCount(1);

  // Reprise par « Plus d'actions », puis abandonnée : le message ne change pas.
  await (await parBouton(page, modifie)).getByRole("button", { name: "Modifier" }).tap();
  await expect(modification).toHaveValue("Réunion à 15 h, salle B.");
  await modification.fill("Un texte abandonné");
  await canal.getByRole("button", { name: "Annuler la modification" }).tap();
  await expect(modification).toHaveCount(0);
  await expect(saisie).toHaveValue("");
  await expect(message(canal, "Réunion à 15 h, salle B.")).toBeVisible();
  await expect(canal).not.toContainText("Un texte abandonné");
});

test("le message d'un autre ne se modifie pas : la feuille ne le propose pas (#985)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const canal = await ouvrirCanal(page, "général");
  const actions = await parAppuiLong(page, message(canal, "tu nous fais le point"));
  await expect(actions.getByRole("button", { name: "Copier le texte" })).toBeVisible();
  await expect(actions.getByRole("button", { name: "Transférer…" })).toBeVisible();
  await expect(actions.getByRole("button", { name: "Modifier" })).toHaveCount(0);
});

test("« Supprimer » : la confirmation cite le message ; « Annuler » le garde, « Supprimer » le remplace (#985)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  const canal = await ouvrirCanal(page, "général");
  const envoye = await envoyer(canal, "Message envoyé trop vite.");
  const avant = await lignes(canal).count();
  const confirmation = page.getByRole("alertdialog", { name: "Supprimer le message ?" });

  await (await parAppuiLong(page, envoye)).getByRole("button", { name: "Supprimer" }).tap();
  await expect(feuille(page)).toBeHidden();
  await expect(confirmation).toContainText("remplacé par « Message supprimé » pour tous les membres");
  await expect(confirmation.getByRole("blockquote")).toContainText("Message envoyé trop vite.");
  await confirmation.getByRole("button", { name: "Annuler" }).tap();
  await expect(confirmation).toBeHidden();
  await expect(envoye).toBeVisible();

  await (await parBouton(page, envoye)).getByRole("button", { name: "Supprimer" }).tap();
  await confirmation.getByRole("button", { name: "Supprimer", exact: true }).tap();
  await expect(confirmation).toBeHidden();
  await expect(canal).not.toContainText("Message envoyé trop vite.");
  // Le message reste à sa place, remplacé : la conversation ne se referme pas sur lui.
  await expect(lignes(canal).last()).toContainText("Message supprimé");
  await expect(lignes(canal)).toHaveCount(avant);
});

test("un message supprimé n'a plus d'actions (#985)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const canal = await ouvrirCanal(page, "général");
  const envoye = await envoyer(canal, "Message envoyé trop vite.");
  await (await parBouton(page, envoye)).getByRole("button", { name: "Supprimer" }).tap();
  await page.getByRole("alertdialog").getByRole("button", { name: "Supprimer", exact: true }).tap();
  const supprime = lignes(canal).last();
  await expect(supprime).toContainText("Message supprimé");
  await expect(supprime.getByRole("button", { name: "Plus d’actions" })).toHaveCount(0);
  // Le bouton qui avait le focus a disparu : le focus reste sur le message, pas dans le vide.
  await expect(supprime).toBeFocused();

  // L'appui long n'ouvre rien non plus ; sur le message d'avant, il ouvre toujours la feuille.
  await appuiLong(page, supprime.getByText("Message supprimé"));
  // Posé après le doigt et plus long que l'appui long (450 ms), ce délai finit après lui.
  await page.evaluate(() => new Promise((fini) => setTimeout(fini, 600)));
  await page.mouse.up();
  await expect(feuille(page)).toHaveCount(0);
  await parAppuiLong(page, message(canal, "tu nous fais le point"));
});

test("« Transférer… » : la destination se cherche et se touche, le message y arrive de sa propre part (#985)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  const canal = await ouvrirCanal(page, "général");
  await (await parAppuiLong(page, message(canal, "tu nous fais le point"))).getByRole("button", { name: "Transférer…" }).tap();
  await expect(feuille(page)).toBeHidden();
  const fenetre = page.getByRole("dialog", { name: "Transférer le message" });
  await expect(fenetre.getByRole("blockquote")).toContainText("Karim Benali");
  await expect(fenetre.getByRole("blockquote")).toContainText("tu nous fais le point");

  // Quelques lettres, sans les accents : il ne reste que le canal cherché.
  const destinations = fenetre.getByRole("listbox", { name: "Destinations" }).getByRole("option");
  await fenetre.getByRole("combobox", { name: "Transférer vers" }).fill("cafe");
  await expect(destinations).toHaveCount(1);
  await destinations.first().tap();
  await expect(fenetre).toBeHidden();
  await expect(page.locator(".toast")).toHaveText("Message transféré dans #café.");
  // Le message d'origine reste dans son canal.
  await expect(message(canal, "tu nous fais le point")).toBeVisible();

  await canal.getByRole("button", { name: "Retour aux canaux" }).tap();
  await expect(canal).toBeHidden();
  const cafe = await ouvrirCanal(page, "café");
  const arrive = lignes(cafe).last();
  await expect(arrive).toContainText("tu nous fais le point sur la bascule Tchap au séminaire ?");
  // C'est le sien : il se modifie, ce qu'on ne peut pas faire du message d'un autre.
  const actions = await parBouton(page, arrive);
  await expect(actions.locator(".m-sheet-preview")).toContainText("Vous");
  await expect(actions.getByRole("button", { name: "Modifier" })).toBeVisible();
});
