// Mentionner une personne avec « @ » (#988), en mode démo : la liste des membres du canal,
// filtrée par la frappe, le choix au clavier, l'étiquette dans la zone de saisie, le message
// envoyé avec sa pastille, et un message qui vous cite mis en avant. L'insertion elle-même,
// vue du clavier du téléphone, a son essai dans `commun/emoji.spec.ts` (#298) ; rien ne
// jouait la liste au clavier, le bouton « @ », l'envoi ni la mise en avant.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const saisie = (page: Page) => page.getByRole("textbox", { name: /^Message dans / });
const personnes = (page: Page) => page.getByRole("listbox", { name: "Personnes à mentionner" });
const messages = (page: Page) => page.getByRole("main").locator(".msg[data-id]");
/** Ce que la zone de saisie montre en étiquette : les mentions choisies (#552). */
const etiquettes = (page: Page) => page.locator(".composer .mention-mirror mark");

test("« @ » ouvre la liste des membres, filtrée par la frappe ; le choix part en mention (#988)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await saisie(page).focus();
  await page.keyboard.type("Merci @");
  // Les membres de #général, le premier déjà choisi.
  await expect(personnes(page).getByRole("option")).toHaveText([/Karim Benali/, /Nadia Haddad/]);
  await expect(personnes(page).getByRole("option").first()).toHaveAttribute("aria-selected", "true");
  // Les flèches changent le choix, en boucle.
  await page.keyboard.press("ArrowDown");
  await expect(personnes(page).getByRole("option", { name: /Nadia Haddad/ })).toHaveAttribute("aria-selected", "true");
  await page.keyboard.press("ArrowDown");
  await expect(personnes(page).getByRole("option", { name: /Karim Benali/ })).toHaveAttribute("aria-selected", "true");
  // La frappe filtre, sans tenir compte de la casse.
  await page.keyboard.type("nad");
  await expect(personnes(page).getByRole("option")).toHaveText([/Nadia Haddad/]);
  await page.keyboard.press("Enter");
  await expect(personnes(page)).toBeHidden();
  await expect(saisie(page)).toHaveValue("Merci @Nadia Haddad ");
  await expect(etiquettes(page)).toHaveText(["@Nadia Haddad"]);

  await page.keyboard.type("pour la relecture");
  await page.keyboard.press("Enter");
  await expect(saisie(page)).toHaveValue("");
  // Le message porte une pastille au nom de la personne, sans le « @ » tapé.
  const envoye = messages(page).last();
  await expect(envoye.locator(".md")).toHaveText("Merci Nadia Haddad pour la relecture");
  const pastille = envoye.locator("a.pill");
  await expect(pastille).toHaveText("Nadia Haddad");
  await expect(pastille).toHaveAttribute("href", "https://matrix.to/#/@nh:demo");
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
  await expect(personnes(page).getByRole("option")).toHaveText([/Karim Benali/, /Nadia Haddad/]);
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
