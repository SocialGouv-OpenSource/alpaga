// Actions d'un message au téléphone (#985), en mode démo : la feuille « Actions du message »
// s'ouvre par un appui long, ou par le bouton « Plus d'actions » qui suit le texte, pour un
// lecteur d'écran ou un clavier. Copier le texte, enregistrer, modifier, supprimer et
// transférer n'y avaient aucun essai. Au téléphone, la modification se fait dans la zone de
// saisie du bas, pas sur le message comme au bureau. « Copier le lien » et « Marquer comme
// non lu » (#958) y sont comme au bureau : le non lu seulement dans un canal, pas dans un fil.
import type { Locator, Page } from "@playwright/test";
import { appuiLong, expect, guetter, ouvrirDemo, test } from "../outils";

const ecranCanaux = (page: Page) => page.getByRole("region", { name: "Canaux" });
const onglets = (page: Page) => page.getByRole("navigation", { name: "Sections" });
const feuille = (page: Page) => page.getByRole("dialog", { name: "Actions du message" });
const fil = (page: Page) => page.getByRole("complementary", { name: "Fil de discussion" });
const lignes = (canal: Locator) => canal.locator(".msg[data-id]");
const message = (canal: Locator, texte: string) => lignes(canal).filter({ hasText: texte }).first();
const rangee = (page: Page, nom: string) => ecranCanaux(page).getByRole("button", { name: new RegExp(`^${nom}(,|$)`) });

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

/** Un double clic sur `mot` : ce qu'il sélectionne dans la page. */
async function selectionner(page: Page, zone: Locator, mot: string) {
  await page.evaluate(() => getSelection()?.removeAllRanges());
  const point = await zone.evaluate((el, mot) => {
    const textes = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
    for (let n = textes.nextNode(); n; n = textes.nextNode()) {
      const debut = n.textContent?.indexOf(mot) ?? -1;
      if (debut < 0) continue;
      const etendue = document.createRange();
      etendue.setStart(n, debut);
      etendue.setEnd(n, debut + mot.length);
      const { x, y, width, height } = etendue.getBoundingClientRect();
      return { x: x + width / 2, y: y + height / 2 };
    }
    throw new Error(`« ${mot} » introuvable`);
  }, mot);
  await page.mouse.dblclick(point.x, point.y);
  return page.evaluate(() => getSelection()?.toString().trim() ?? "");
}

test("« Sélectionner du texte… » : le message en entier, où un mot se sélectionne (#2041)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const canal = await ouvrirCanal(page, "général");
  const envoye = await envoyer(canal, "Dossier 48213\nVoir [la procédure](https://exemple.fr/p) avant **jeudi**.", "Dossier 48213");
  // Dans la conversation, le doigt ouvre les actions : rien ne s'y sélectionne.
  expect(await selectionner(page, envoye.locator(".md"), "48213")).toBe("");

  const actions = await parAppuiLong(page, envoye);
  await actions.getByRole("button", { name: "Sélectionner du texte…" }).tap();
  const texte = page.getByRole("dialog", { name: "Texte du message" });
  await expect(texte).toBeVisible();
  const zone = texte.locator(".m-sheet-text");
  await expect(zone).toBeFocused();
  // Ses deux lignes, et sa mise en forme.
  expect((await zone.innerText()).trim()).toBe("Dossier 48213\nVoir la procédure avant jeudi.");
  await expect(zone.locator("strong")).toHaveText("jeudi");
  expect(await selectionner(page, zone, "48213")).toBe("48213");
  // Le texte d'un lien aussi, sans l'ouvrir.
  expect(await selectionner(page, zone, "procédure")).toBe("procédure");
  await expect(texte).toBeVisible();

  await texte.getByRole("button", { name: "Fermer" }).tap();
  await expect(texte).toBeHidden();
  // Rouvertes, les actions reviennent.
  await expect((await parAppuiLong(page, envoye)).getByRole("button", { name: "Copier le texte" })).toBeVisible();
});

test("« Sélectionner du texte… » : un texte masqué le reste, et ne se sélectionne pas (#2041)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const canal = await ouvrirCanal(page, "migration-tchap");
  const actions = await parBouton(page, message(canal, "Solution du quiz"));
  await actions.getByRole("button", { name: "Sélectionner du texte…" }).tap();
  const zone = page.getByRole("dialog", { name: "Texte du message" }).locator(".m-sheet-text");
  const masque = zone.getByRole("button", { name: /^Texte masqué/ });
  await expect(masque).toBeVisible();
  await expect(masque).toHaveCSS("-webkit-user-select", "none");
  // Affiché, il se sélectionne comme le reste.
  await masque.tap();
  await expect(masque).toHaveCount(0);
  expect(await selectionner(page, zone, "janvier")).toBe("janvier");
});

test("« Copier le lien » : le lien du message part au presse-papiers, pas celui du canal (#958)", async ({ page, depart }) => {
  await noterLesCopies(page);
  await ouvrirDemo(page, depart);
  const canal = await ouvrirCanal(page, "général");
  const envoye = await envoyer(canal, "La décision est là.");
  const id = await envoye.getAttribute("data-id");
  expect(id).toBeTruthy();

  await (await parAppuiLong(page, envoye)).getByRole("button", { name: "Copier le lien" }).tap();
  await expect(feuille(page)).toBeHidden();
  await expect.poll(() => copies(page)).toHaveLength(1);
  const [lien] = await copies(page);
  // Le lien du canal, puis l'identifiant du message : c'est lui que Tchap ouvrira.
  const forme = /^https:\/\/matrix\.to\/#\/([^/?]+)\/(\$[^/?]+)\?via=/.exec(lien);
  expect(forme, `lien copié : ${lien}`).not.toBeNull();
  expect(forme?.[2]).toBe(`$${id}`);
  // Android 13 et plus confirme lui-même chaque copie : Alpaga n'ajoute pas la sienne.
  const systemeConfirme = await page.evaluate(
    () => Number(/Android (\d+)/.exec(navigator.userAgent)?.[1] ?? 0) >= 13,
  );
  if (systemeConfirme) await expect(page.locator(".toast")).toHaveCount(0);
  else await expect(page.locator(".toast")).toHaveText("Lien du message copié : collé dans un document, il ouvre le message dans Tchap.");
});

test("« Marquer comme non lu » : le canal redevient non lu et c'est annoncé ; dans un fil, la feuille ne le propose pas (#958)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  const canal = await ouvrirCanal(page, "général");
  const cible = message(canal, "tu nous fais le point");

  // Le canal, d'abord : l'action y est, et elle est annoncée aux lecteurs d'écran.
  const annonces = await guetter(page.locator(".live-region"));
  await (await parBouton(page, cible)).getByRole("button", { name: "Marquer comme non lu" }).tap();
  await expect(feuille(page)).toBeHidden();
  await expect.poll(annonces).toContain("Canal marqué comme non lu à partir de ce message.");
  // De retour dans la liste : le canal est non lu, les autres n'ont pas changé.
  await canal.getByRole("button", { name: "Retour aux canaux" }).tap();
  await expect(canal).toBeHidden();
  await expect(rangee(page, "général")).toHaveAccessibleName("général, non lu");
  await expect(rangee(page, "support-utilisateurs")).toHaveAccessibleName("support-utilisateurs, 2 non lus");

  // Dans un fil, en revanche, la feuille ne propose pas de marquer le canal non lu ;
  // « Copier le lien », lui, y reste.
  await ouvrirCanal(page, "général");
  await (await parBouton(page, cible)).getByRole("button", { name: "Répondre dans le fil" }).tap();
  await expect(fil(page)).toBeVisible();
  const reponse = fil(page).locator(".msg[data-id]").last();
  await fil(page).getByRole("textbox", { name: "Répondre dans le fil" }).fill("Je m’inscris pour le séminaire.");
  await fil(page).getByRole("button", { name: "Envoyer" }).tap();
  await expect(reponse).toContainText("Je m’inscris pour le séminaire.");
  const dansLeFil = await parAppuiLong(page, reponse);
  await expect(dansLeFil.getByRole("button", { name: "Copier le lien" })).toBeVisible();
  await expect(dansLeFil.getByRole("button", { name: "Marquer comme non lu" })).toHaveCount(0);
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

test("réagir depuis la feuille du message : ajoutée puis retirée, et c'est annoncé (#1960)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const canal = await ouvrirCanal(page, "café");
  const cible = await envoyer(canal, "Qui vient ?");
  const annonce = page.locator(".live-region");
  for (const [phrase, pastilles] of [["Réaction 👍 ajoutée.", 1], ["Réaction 👍 retirée.", 0]] as const) {
    await parAppuiLong(page, cible);
    await feuille(page).getByRole("button", { name: "Réagir 👍" }).tap();
    await expect(feuille(page)).toBeHidden();
    await expect(cible.getByRole("button", { name: "👍 : vous" })).toHaveCount(pastilles);
    await expect(annonce).toHaveText(phrase);
  }
});

test("« Messages enregistrés » : toucher un message enregistré referme la vue et montre son canal (#1538)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  const canal = await ouvrirCanal(page, "général");
  const cible = message(canal, "tu nous fais le point");
  await (await parBouton(page, cible)).getByRole("button", { name: "Enregistrer", exact: true }).tap();
  await expect(feuille(page)).toBeHidden();
  await expect(cible).toContainText("Enregistré");

  await canal.getByRole("button", { name: "Retour aux canaux" }).tap();
  await expect(canal).toBeHidden();
  await onglets(page).getByRole("button", { name: /^Compte/ }).tap();
  await page.getByRole("region", { name: "Compte" }).getByRole("button", { name: "Messages enregistrés (1)" }).tap();
  const enregistres = page.getByRole("complementary", { name: "Messages enregistrés" });

  // Toucher le message : la vue s'efface, et le canal paraît, le message en vue. La vue restée
  // par-dessus, le toucher semblait sans effet. Le canal se referme comme toujours.
  await enregistres.getByRole("button", { name: /tu nous fais le point/ }).tap();
  await expect(enregistres).toBeHidden();
  await expect(canal).toBeVisible();
  await expect(cible).toBeInViewport();
  await canal.getByRole("button", { name: "Retour aux canaux" }).tap();
  await expect(canal).toBeHidden();
  await onglets(page).getByRole("button", { name: /^Compte/ }).tap();
  await expect(page.getByRole("region", { name: "Compte" })).toBeVisible();
});

test("« Épingler au canal » : le message entre dans « Messages épinglés » et la feuille dit « Retirer des épinglés » ; sans le droit, ni l'un ni l'autre (#957)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  const canal = await ouvrirCanal(page, "général");
  const cible = message(canal, "tu nous fais le point");
  const epingles = page.getByRole("complementary", { name: "Messages épinglés" });
  /** Les options du canal, puis « Messages épinglés ». */
  const voirLesEpingles = async () => {
    await canal.getByRole("button", { name: /^#général/ }).tap();
    await page.getByRole("dialog", { name: "Options du canal" }).getByRole("button", { name: "Messages épinglés" }).tap();
    await expect(epingles).toBeVisible();
  };

  await (await parBouton(page, cible)).getByRole("button", { name: "Épingler au canal" }).tap();
  await expect(feuille(page)).toBeHidden();
  await voirLesEpingles();
  await expect(epingles.getByRole("listitem").filter({ hasText: "tu nous fais le point" })).toHaveCount(1);
  await epingles.getByRole("button", { name: "Fermer le panneau" }).tap();
  await expect(epingles).toBeHidden();

  // Épinglé : la feuille dit l'inverse, et le retire.
  await (await parAppuiLong(page, cible)).getByRole("button", { name: "Retirer des épinglés" }).tap();
  await expect(feuille(page)).toBeHidden();
  await voirLesEpingles();
  await expect(epingles).not.toContainText("tu nous fais le point");
  await epingles.getByRole("button", { name: "Fermer le panneau" }).tap();
  await expect(epingles).toBeHidden();

  // Dans « annonces », où la démo ne donne pas le droit d'épingler : pas d'action.
  await canal.getByRole("button", { name: "Retour aux canaux" }).tap();
  const annonces = await ouvrirCanal(page, "annonces");
  const sansDroit = await parAppuiLong(page, annonces.locator(".msg[data-id]").last());
  await expect(sansDroit.getByRole("button", { name: "Copier le lien" })).toBeVisible();
  await expect(sansDroit.getByRole("button", { name: "Épingler au canal" })).toHaveCount(0);
  await expect(sansDroit.getByRole("button", { name: "Retirer des épinglés" })).toHaveCount(0);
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
