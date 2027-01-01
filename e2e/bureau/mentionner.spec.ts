// Mentionner une personne avec « @ » (#988), en mode démo : la liste des membres du canal et
// de ses invités (#1181), filtrée par la frappe, le choix au clavier, l'étiquette dans la zone
// de saisie, le message envoyé avec sa pastille, et un message qui vous cite mis en avant.
// L'insertion elle-même, vue du clavier du téléphone, a son essai dans `commun/emoji.spec.ts`
// (#298) ; rien ne jouait la liste au clavier, le bouton « @ », l'envoi ni la mise en avant.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const saisie = (page: Page) => page.getByRole("textbox", { name: /^Message dans / });
const personnes = (page: Page) => page.getByRole("listbox", { name: "Personnes à mentionner" });
const messages = (page: Page) => page.getByRole("main").locator(".msg[data-id]");
/** Ce que la zone de saisie montre en étiquette : les mentions choisies (#552). */
const etiquettes = (page: Page) => page.locator(".composer .mention-mirror mark");
/**
 * La liste une fois les membres de #général lus. Ils arrivent un peu après la première « @ »
 * (250 ms en démo) ; avant, la liste ne propose que ceux qui ont écrit dans le canal. Un essai
 * qui lisait cette première liste passait sur une machine rapide et échouait dans la file :
 * chaque essai attend donc celle-ci avant d'agir. Les cinq premiers membres, celui qui a écrit
 * le dernier d'abord, puis tout le canal.
 */
const MEMBRES = [/Karim Benali/, /Julie Moreau/, /Luc Petit/, /Marie Lefèvre/, /Sophie Martin/, /Prévenir les 7 membres/];

test("« @ » ouvre la liste des membres, filtrée par la frappe ; le choix part en mention (#988)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await saisie(page).focus();
  await page.keyboard.type("Merci @");
  // Les membres de #général, le premier déjà choisi.
  await expect(personnes(page).getByRole("option")).toHaveText(MEMBRES);
  await expect(personnes(page).getByRole("option").first()).toHaveAttribute("aria-selected", "true");
  // Les flèches changent le choix, en boucle : du premier, ↑ va au dernier.
  await page.keyboard.press("ArrowDown");
  await expect(personnes(page).getByRole("option", { name: /Julie Moreau/ })).toHaveAttribute("aria-selected", "true");
  await page.keyboard.press("ArrowUp");
  await expect(personnes(page).getByRole("option", { name: /Karim Benali/ })).toHaveAttribute("aria-selected", "true");
  await page.keyboard.press("ArrowUp");
  await expect(personnes(page).getByRole("option").last()).toHaveAttribute("aria-selected", "true");
  // La frappe filtre, sans tenir compte de la casse.
  await page.keyboard.type("SOP");
  await expect(personnes(page).getByRole("option")).toHaveText([/Sophie Martin/]);
  await page.keyboard.press("Enter");
  await expect(personnes(page)).toBeHidden();
  await expect(saisie(page)).toHaveValue("Merci @Sophie Martin ");
  await expect(etiquettes(page)).toHaveText(["@Sophie Martin"]);

  await page.keyboard.type("pour la relecture");
  await page.keyboard.press("Enter");
  await expect(saisie(page)).toHaveValue("");
  // Le message porte une pastille au nom de la personne, sans le « @ » tapé.
  const envoye = messages(page).last();
  await expect(envoye.locator(".md")).toHaveText("Merci Sophie Martin pour la relecture");
  const pastille = envoye.locator("a.pill");
  await expect(pastille).toHaveText("Sophie Martin");
  await expect(pastille).toHaveAttribute("href", "https://matrix.to/#/@sm:demo");
});

test("Échap ferme la liste sans rien choisir ; le bouton « Mentionner quelqu'un » la rouvre (#988)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await saisie(page).focus();
  await page.keyboard.type("Voir avec @kar");
  await expect(personnes(page).getByRole("option")).toHaveText([/Karim Benali/]);
  await page.keyboard.press("Escape");
  await expect(personnes(page)).toBeHidden();
  // Rien n'est choisi : le texte reste tel qu'il a été tapé, sans étiquette, et part tel quel.
  await expect(saisie(page)).toHaveValue("Voir avec @kar");
  await expect(saisie(page)).toBeFocused();
  await expect(etiquettes(page)).toHaveCount(0);
  await page.keyboard.press("Enter");
  await expect(messages(page).last().locator(".md")).toHaveText("Voir avec @kar");
  await expect(messages(page).last().locator("a.pill")).toHaveCount(0);

  // Le bouton pose « @ » et ouvre la même liste, le focus dans la zone de saisie.
  await page.getByRole("button", { name: "Mentionner quelqu’un" }).click();
  await expect(personnes(page).getByRole("option")).toHaveText(MEMBRES);
  await expect(saisie(page)).toHaveValue("@");
  await expect(saisie(page)).toBeFocused();
  // Un nom que personne ne porte dans le canal : la liste se ferme.
  await page.keyboard.type("zzz");
  await expect(personnes(page)).toBeHidden();
});

test("un message qui vous cite, ou qui cite tout le canal, est mis en avant (#988)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const pourTous = messages(page).filter({ hasText: "@room rappel : séminaire de direction" });
  const pourVous = messages(page).filter({ hasText: "@vous tu nous fais le point" });
  await expect(pourTous).toHaveClass(/\bhighlight\b/);
  await expect(pourVous).toHaveClass(/\bhighlight\b/);

  // Un message ordinaire, le vôtre ici, ne l'est pas : son fond est celui de la conversation.
  await saisie(page).fill("Bien noté.");
  await saisie(page).press("Enter");
  const ordinaire = messages(page).filter({ hasText: "Bien noté." });
  await expect(ordinaire).not.toHaveClass(/\bhighlight\b/);
  const fond = (message: typeof ordinaire) => message.evaluate((el) => getComputedStyle(el).backgroundColor);
  expect(await fond(pourVous)).not.toBe(await fond(ordinaire));
  expect(await fond(pourTous)).toBe(await fond(pourVous));
});

test("une personne invitée, pas encore entrée, se mentionne aussi ; « @room » ne la compte pas (#1181)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  // La liste est déjà lue avant l'invitation : l'invitation doit la faire relire.
  await saisie(page).focus();
  await page.keyboard.type("@");
  await expect(personnes(page).getByRole("option")).toHaveText(MEMBRES);
  await page.keyboard.press("Backspace");

  await page.getByTitle("Gérer le canal").click();
  await page.getByRole("menuitem", { name: "Inviter des personnes" }).click();
  const fenetre = page.getByRole("dialog", { name: "Inviter des personnes" });
  await fenetre.getByRole("searchbox", { name: "Nom ou adresse e-mail" }).fill("camille");
  const rangee = fenetre.locator(".browse-row");
  await expect(rangee).toContainText("Camille Roux");
  await rangee.getByRole("button", { name: "Inviter" }).click();
  await expect(rangee).toContainText("Invité ✓");
  await fenetre.getByRole("button", { name: "Terminé" }).click();
  await expect(fenetre).toBeHidden();

  // L'invitée est proposée. Tant que la liste n'est pas relue, l'ancienne s'affiche : la
  // trouver prouve la relecture, avant de regarder la liste entière.
  await saisie(page).focus();
  await page.keyboard.type("Bienvenue @cam");
  await expect(personnes(page).getByRole("option")).toHaveText([/Camille Roux/]);
  // Sans frappe, les membres entrés passent avant l'invitée, et « @room » compte toujours 7
  // membres : une invitée ne reçoit rien du canal avant d'y entrer.
  for (let i = 0; i < 3; i++) await page.keyboard.press("Backspace");
  await expect(personnes(page).getByRole("option")).toHaveText(MEMBRES);
  await page.keyboard.type("cam");
  await expect(personnes(page).getByRole("option")).toHaveText([/Camille Roux/]);
  await page.keyboard.press("Enter");
  await expect(saisie(page)).toHaveValue("Bienvenue @Camille Roux ");
  await page.keyboard.press("Enter");
  // La pastille pointe sur l'invitée. Son nom vient des messages chargés, ou de l'identifiant :
  // ceux de la démo n'ont pas le suffixe de Tchap qui donne « Prénom Nom ».
  const pastille = messages(page).last().locator("a.pill");
  await expect(pastille).toHaveAttribute("href", "https://matrix.to/#/@camille.roux:demo");
});

const confirmation = (page: Page) => page.getByRole("alertdialog", { name: /^Prévenir les 186 membres de #général\s\?$/ });

test("« @room » dans un grand canal : rien ne part sans confirmation, et « Annuler » rend le texte (#1827)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await saisie(page).focus();
  await page.keyboard.type("@room point à 10 h");
  const avant = await messages(page).count();
  await page.keyboard.press("Enter");
  await expect(confirmation(page)).toBeVisible();
  // Un second Entrée ne confirme pas par mégarde : le focus est sur « Annuler ».
  await expect(confirmation(page).getByRole("button", { name: "Annuler" })).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(confirmation(page)).toBeHidden();
  await expect(saisie(page)).toHaveValue("@room point à 10 h");
  await expect(saisie(page)).toBeFocused();
  expect(await messages(page).count()).toBe(avant);

  await page.keyboard.press("Enter");
  await confirmation(page).getByRole("button", { name: "Envoyer" }).click();
  await expect(messages(page).last().locator(".md")).toHaveText("@room point à 10 h");
  await expect(saisie(page)).toHaveValue("");
  await expect(saisie(page)).toBeFocused();

  // Modifié sans rien ajouter, il ne prévient pas de nouveau : pas de question.
  await page.keyboard.press("ArrowUp");
  const modification = page.getByRole("textbox", { name: "Modifier le message" });
  await expect(modification).toBeFocused();
  await modification.fill("@room point à 11 h");
  await page.keyboard.press("Enter");
  await expect(messages(page).last().locator(".md")).toContainText("@room point à 11 h");
  await expect(confirmation(page)).toBeHidden();
});

test("« @room » ajouté en modifiant un message demande aussi, et garde la modification ouverte (#1827)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await saisie(page).fill("Point à 10 h");
  await saisie(page).press("Enter");
  await expect(messages(page).last().locator(".md")).toHaveText("Point à 10 h");
  const modification = page.getByRole("textbox", { name: "Modifier le message" });
  // Le message doit être parti pour se modifier.
  await expect(async () => {
    await saisie(page).press("ArrowUp");
    await expect(modification).toBeFocused({ timeout: 500 });
  }).toPass();
  await modification.fill("@room point à 10 h");
  await page.keyboard.press("Enter");
  await expect(confirmation(page)).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(confirmation(page)).toBeHidden();
  await expect(modification).toHaveValue("@room point à 10 h");
  await expect(modification).toBeFocused();

  await page.keyboard.press("Enter");
  await confirmation(page).getByRole("button", { name: "Enregistrer" }).click();
  await expect(modification).toBeHidden();
  await expect(messages(page).last().locator(".md")).toContainText("@room point à 10 h");
  await expect(saisie(page)).toBeFocused();
});

test("citer une personne absente du canal : la liste et un avis le disent, « Inviter » l'invite (#1824)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  // Une conversation privée avec elle la fait connaître ; elle n'est pas dans #général.
  await saisie(page).focus();
  await page.keyboard.type("Merci @nad");
  await expect(personnes(page).getByRole("option")).toHaveText([/Nadia Haddad.*pas dans ce canal/]);
  await expect(personnes(page).getByText("Pas dans ce canal", { exact: true })).toBeVisible();
  await page.keyboard.press("Enter");
  await expect(saisie(page)).toHaveValue("Merci @Nadia Haddad ");

  const avis = page.locator(".composer-absent");
  await expect(avis).toContainText("n’est pas dans ce canal et ne recevra pas de notification.");
  await expect(page.getByRole("status").filter({ hasText: "Nadia Haddad n’est pas dans ce canal" })).toHaveCount(1);
  // Rien ne part sans le clic ; ensuite l'avis s'en va, et l'on continue d'écrire.
  await avis.getByRole("button", { name: "Inviter Nadia Haddad dans ce canal" }).click();
  await expect(avis).toHaveCount(0);
  await expect(page.getByText("Invitation envoyée à Nadia Haddad.")).toBeVisible();
  await expect(saisie(page)).toBeFocused();
  await page.keyboard.type("pour la relecture");
  await page.keyboard.press("Enter");
  await expect(messages(page).last().locator("a.pill")).toHaveAttribute("href", "https://matrix.to/#/@nh:demo");

  // Invitée, elle se cite désormais comme les membres, sans avis.
  await page.keyboard.type("@nad");
  await expect(personnes(page).getByRole("option")).toHaveText([/Nadia Haddad/]);
  await expect(personnes(page).getByText("Pas dans ce canal", { exact: true })).toHaveCount(0);
});
