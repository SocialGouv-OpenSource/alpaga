// Parcours du téléphone en mode démo (#117) : les parcours du bureau (#116), au doigt,
// dans WebKit (iPhone) et Chromium (Android). Chaque écran se referme par son
// bouton Retour ou par le retour du système (bouton ou geste d'Android).
// L'interface seule : ni le moteur Rust, ni Tchap. Les données de la démo sont fictives.
import type { Locator, Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const onglets = (page: Page) => page.getByRole("navigation", { name: "Sections" });
const ecranCanaux = (page: Page) => page.getByRole("region", { name: "Canaux" });
const canal = (page: Page, nom: string) => page.getByRole("region", { name: nom, exact: true });
const fil = (page: Page) => page.getByRole("complementary", { name: "Fil de discussion" });

/** Ouvre un canal depuis la liste, au doigt. */
async function ouvrirCanal(page: Page, nom: string) {
  await ecranCanaux(page).getByRole("button", { name: new RegExp(`^${nom}(,|$)`) }).tap();
  const ecran = canal(page, `#${nom}`);
  await expect(ecran).toBeVisible();
  return ecran;
}

/** Écrit dans la zone de saisie d'un écran, puis touche son bouton « Envoyer ». */
async function envoyer(page: Page, ecran: Locator, saisie: string, texte: string) {
  const champ = ecran.getByRole("textbox", { name: saisie });
  await champ.tap();
  await page.keyboard.type(texte);
  await ecran.getByRole("button", { name: "Envoyer" }).tap();
  await expect(champ).toHaveValue("");
}

/** Appui long sur un message : la feuille de ses actions. */
async function actionsDuMessage(page: Page, message: Locator) {
  const cadre = await message.boundingBox();
  if (!cadre) throw new Error("message invisible");
  await page.mouse.move(cadre.x + 30, cadre.y + 10);
  await page.mouse.down();
  const feuille = page.getByRole("dialog", { name: "Actions du message" });
  await expect(feuille).toBeVisible();
  await page.mouse.up();
  return feuille;
}

test("ouvrir une équipe et un canal, envoyer un message, puis revenir à la liste", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const atlas = page.getByRole("navigation", { name: "Équipes" }).getByRole("button", { name: /^Projet Atlas/ });
  await atlas.tap();
  await expect(atlas).toHaveAttribute("aria-pressed", "true");
  const ecran = await ouvrirCanal(page, "atlas-dev");
  await expect(ecran).toContainText("Revue de code ouverte");
  // Le canal recouvre la liste et les onglets.
  await expect(onglets(page)).toHaveAttribute("inert", "");

  await envoyer(page, ecran, "Message dans #atlas-dev", "Je regarde la revue avant midi.");
  await expect(ecran.locator(".msg[data-id]").last()).toContainText("Je regarde la revue avant midi.");
  // Son propre message n'est pas annoncé aux lecteurs d'écran (#155).
  await expect(page.getByRole("log", { name: "Messages qui arrivent" })).not.toContainText("Je regarde la revue");

  await ecran.getByRole("button", { name: "Retour aux canaux" }).tap();
  await expect(ecran).toBeHidden();
  await expect(ecranCanaux(page)).toBeVisible();
  await expect(atlas).toHaveAttribute("aria-pressed", "true");
  await expect(onglets(page)).not.toHaveAttribute("inert", /.*/);
});

test("répondre dans un fil, puis le retrouver dans l'onglet Fils", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const general = await ouvrirCanal(page, "général");
  const message = general.locator(".msg[data-id]").last();
  const feuille = await actionsDuMessage(page, message);
  await feuille.getByRole("button", { name: "Répondre dans le fil" }).tap();
  await expect(feuille).toBeHidden();
  await expect(fil(page)).toBeVisible();
  await expect(fil(page).getByRole("heading", { level: 1, name: "Fil de discussion" })).toBeVisible();
  // Le fil recouvre le canal.
  await expect(general).toHaveAttribute("inert", "");

  await envoyer(page, fil(page), "Répondre dans le fil", "Je m’inscris pour le séminaire.");
  await expect(fil(page)).toContainText("Je m’inscris pour le séminaire.");
  await fil(page).getByRole("button", { name: "Fermer le panneau" }).tap();
  await expect(fil(page)).toBeHidden();
  await expect(message.getByRole("button", { name: /^1 réponse/ })).toBeVisible();

  await general.getByRole("button", { name: "Retour aux canaux" }).tap();
  await onglets(page).getByRole("button", { name: /^Fils/ }).tap();
  const fils = page.getByRole("region", { name: "Fils de discussion" });
  await expect(fils.getByRole("heading", { level: 1, name: "Fils de discussion" })).toBeVisible();
  // Le fil y figure depuis la réponse : le canal, le message d'origine et le nombre de réponses.
  await fils.getByRole("button", { name: /^#général · .*1 réponse/ }).tap();
  await expect(fil(page)).toContainText("Je m’inscris pour le séminaire.");
});

test("ouvrir depuis l'onglet Mentions un canal où l'on est cité, puis revenir", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const ongletMentions = onglets(page).getByRole("button", { name: /^Mentions/ });
  const nonLues = async () => Number((await ongletMentions.getAttribute("aria-label"))?.match(/(\d+) non lues?$/)?.[1] ?? 0);
  const avant = await nonLues();
  await ongletMentions.tap();
  const mentions = page.getByRole("complementary", { name: "Mentions" });
  await expect(mentions.getByRole("heading", { level: 1, name: "Mentions" })).toBeVisible();
  const produit = mentions.getByRole("button", { name: /^#équipe-produit\s*2$/ });
  await produit.tap();
  const ecran = canal(page, "#équipe-produit");
  await expect(ecran).toBeVisible();

  await page.goBack();
  await expect(ecran).toBeHidden();
  // Ses deux mentions sont lues : le canal quitte la liste et la pastille de l'onglet baisse d'autant.
  await expect(mentions.getByRole("heading", { level: 1, name: "Mentions" })).toBeVisible();
  await expect(produit).toBeHidden();
  await expect.poll(nonLues).toBe(avant - 2);
});

test("l'onglet Rechercher trouve aussi les canaux et les personnes (#178)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await onglets(page).getByRole("button", { name: "Rechercher", exact: true }).tap();
  const recherche = page.getByRole("complementary", { name: "Recherche" });
  await recherche.getByRole("searchbox").fill("café");
  const canaux = recherche.getByRole("list", { name: "Canaux" });
  await canaux.getByRole("button", { name: /^#café/ }).tap();
  await expect(canal(page, "#café")).toBeVisible();
});

test("chercher un message, l'ouvrir, puis revenir par le retour du système", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await onglets(page).getByRole("button", { name: "Rechercher", exact: true }).tap();
  const recherche = page.getByRole("complementary", { name: "Recherche" });
  const champ = recherche.getByRole("searchbox");
  await champ.tap();
  await page.keyboard.type("Revue de code");
  const resultat = recherche.getByRole("button", { name: /Revue de code ouverte/ });
  await expect(resultat).toBeVisible();
  // Le résultat ouvre son canal, dans une autre équipe.
  await resultat.tap();
  const ecran = canal(page, "#atlas-dev");
  await expect(ecran).toBeVisible();

  // Le retour du système ferme l'écran du dessus : d'abord le canal, la recherche intacte…
  await page.goBack();
  await expect(ecran).toBeHidden();
  await expect(champ).toHaveValue("Revue de code");
  await expect(resultat).toBeVisible();
  // … puis l'onglet, qui rend la liste des canaux.
  await page.goBack();
  await expect(ecranCanaux(page)).toBeVisible();
  await expect(onglets(page).getByRole("button", { name: /^Canaux/ })).toHaveAttribute("aria-current", "page");
});

test("thèmes clair et sombre, gardés d'un lancement à l'autre", async ({ page, depart }) => {
  await page.emulateMedia({ colorScheme: "light" });
  await ouvrirDemo(page, depart);
  const html = page.locator("html");
  await expect(html).toHaveAttribute("data-theme", "light");
  const apparence = async () => {
    await onglets(page).getByRole("button", { name: /^Compte/ }).tap();
    await page.getByRole("region", { name: "Compte" }).getByRole("button", { name: "Apparence" }).tap();
    const fenetre = page.getByRole("dialog", { name: "Apparence" });
    await expect(fenetre).toBeVisible();
    return fenetre;
  };

  await (await apparence()).getByRole("radio", { name: /Sombre/ }).check();
  await expect(html).toHaveAttribute("data-theme", "dark");
  // Le retour du système ferme la fenêtre.
  await page.goBack();
  await expect(page.getByRole("dialog", { name: "Apparence" })).toBeHidden();
  await page.reload();
  await expect(page.getByRole("log", { name: "Messages qui arrivent" })).toBeAttached();
  await expect(html).toHaveAttribute("data-theme", "dark");

  // « Système » suit le réglage du téléphone, même quand il change.
  const fenetre = await apparence();
  await fenetre.getByRole("radio", { name: /Système/ }).check();
  await expect(html).toHaveAttribute("data-theme", "light");
  await page.emulateMedia({ colorScheme: "dark" });
  await expect(html).toHaveAttribute("data-theme", "dark");
  await fenetre.getByRole("radio", { name: /Clair/ }).check();
  await expect(html).toHaveAttribute("data-theme", "light");
});
