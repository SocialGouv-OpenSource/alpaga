// Parcours du téléphone en mode démo (#117) : les parcours du bureau (#116), au doigt,
// dans WebKit (iPhone) et Chromium (Android). Chaque écran se referme par son
// bouton Retour ou par le retour du système (bouton ou geste d'Android).
// L'interface seule : ni le moteur Rust, ni Tchap. Les données de la démo sont fictives.
import type { Locator, Page } from "@playwright/test";
import { appuiLong, expect, ouvrirDemo, test } from "../outils";

const onglets = (page: Page) => page.getByRole("navigation", { name: "Sections" });
const ecranCanaux = (page: Page) => page.getByRole("region", { name: "Canaux" });
const canal = (page: Page, nom: string) => page.getByRole("region", { name: nom, exact: true });
const fil = (page: Page) => page.getByRole("complementary", { name: "Fil de discussion" });
const tiroirEquipes = (page: Page) => page.getByRole("dialog", { name: "Équipes" });
/** Le titre de l'écran des canaux : le nom de l'équipe affichée. */
const titreCanaux = (page: Page) => ecranCanaux(page).getByRole("heading", { level: 1 });

/** Choisit une équipe dans le tiroir des équipes, ouvert par le bouton de l'en-tête (#269). */
async function choisirEquipe(page: Page, nom: string) {
  await ecranCanaux(page).getByRole("button", { name: /^Équipes/ }).tap();
  await tiroirEquipes(page).getByRole("button", { name: new RegExp(`^${nom}`) }).tap();
  // Le tiroir se referme une fois l'équipe choisie.
  await expect(tiroirEquipes(page)).toBeHidden();
  await expect(titreCanaux(page)).toContainText(nom);
}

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

/**
 * Appui long sur un message : la feuille de ses actions. Le doigt se pose une fois le
 * message immobile et bien sous lui (`appuiLong` l'attend) : à l'ouverture, la conversation
 * peut encore glisser, et un appui posé à l'ancienne place du message tomberait à côté,
 * sans feuille (#446, #727).
 */
async function actionsDuMessage(page: Page, message: Locator) {
  await appuiLong(page, message, { x: 30, y: 10 });
  const feuille = page.getByRole("dialog", { name: "Actions du message" });
  await expect(feuille).toBeVisible();
  await page.mouse.up();
  return feuille;
}

test("ouvrir une équipe et un canal, envoyer un message, puis revenir à la liste", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await choisirEquipe(page, "Projet Atlas");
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
  await expect(titreCanaux(page)).toContainText("Projet Atlas");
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
  // « Voir dans le canal » (#1673) n'est proposé qu'au bureau, où les deux sont côte à côte (#1819).
  await expect(fil(page).getByRole("button", { name: "Voir dans le canal" })).toHaveCount(0);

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
  await fenetre.getByRole("radiogroup", { name: "Thème" }).getByRole("radio", { name: "Système" }).check();
  await expect(html).toHaveAttribute("data-theme", "light");
  await page.emulateMedia({ colorScheme: "dark" });
  await expect(html).toHaveAttribute("data-theme", "dark");
  await fenetre.getByRole("radio", { name: /Clair/ }).check();
  await expect(html).toHaveAttribute("data-theme", "light");
});

test("équipes cachées par défaut : glissement vers la droite, Retour, bouton de l'en-tête (#269)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const tiroir = tiroirEquipes(page);
  await expect(tiroir).toBeHidden();
  await expect(page.getByRole("navigation", { name: "Équipes" })).toHaveCount(0);

  // Un glissement vers la droite, parti du milieu de la liste, ouvre le tiroir…
  const liste = await ecranCanaux(page).getByRole("button", { name: /^général(,|$)/ }).boundingBox();
  if (!liste) throw new Error("liste invisible");
  await page.mouse.move(liste.x + 60, liste.y + 10);
  await page.mouse.down();
  await page.mouse.move(liste.x + 180, liste.y + 20, { steps: 6 });
  await page.mouse.up();
  await expect(tiroir).toBeVisible();
  // … sans ouvrir le canal sous le doigt.
  await expect(canal(page, "#général")).toHaveCount(0);
  // Le retour du système le referme.
  await page.goBack();
  await expect(tiroir).toBeHidden();
  await expect(ecranCanaux(page)).toBeVisible();

  // Le bouton de l'en-tête l'ouvre sur l'équipe affichée ; toucher à côté le referme.
  const bouton = ecranCanaux(page).getByRole("button", { name: /^Équipes/ });
  await bouton.tap();
  await expect(bouton).toHaveAttribute("aria-expanded", "true");
  await expect(tiroir.getByRole("button", { name: /^Direction du numérique/ })).toHaveAttribute("aria-pressed", "true");
  await page.touchscreen.tap(360, 400);
  await expect(tiroir).toBeHidden();
  await expect(bouton).toHaveAttribute("aria-expanded", "false");
  await expect(titreCanaux(page)).toContainText("Direction du numérique");
});

test("équipes : un vrai glissement du doigt ouvre le tiroir, un autre le referme, et le toucher qui suit passe (Chromium, comme la WebView d'Android)", async ({ page, depart, browserName }) => {
  test.skip(browserName !== "chromium", "glissement au doigt par le protocole de Chromium");
  await ouvrirDemo(page, depart);
  const cdp = await page.context().newCDPSession(page);
  /** Un doigt posé, déplacé en 6 pas, puis levé : le navigateur décide seul s'il fait défiler. */
  const glisser = async (x: number, y: number, dx: number, dy = 6) => {
    await cdp.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x, y }] });
    for (let i = 1; i <= 6; i++)
      await cdp.send("Input.dispatchTouchEvent", { type: "touchMove", touchPoints: [{ x: x + (dx * i) / 6, y: y + (dy * i) / 6 }] });
    await cdp.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
  };
  // Un glissement vertical fait toujours défiler la liste : seul le geste horizontal la bloque.
  const liste = page.locator(".m-home > .m-scroll");
  await glisser(200, 600, 0, -150);
  await expect.poll(() => liste.evaluate((el) => el.scrollTop)).toBeGreaterThan(0);
  await liste.evaluate((el) => el.scrollTo(0, 0));

  const ligne = await ecranCanaux(page).getByRole("button", { name: /^général(,|$)/ }).boundingBox();
  if (!ligne) throw new Error("liste invisible");
  // La liste défile verticalement : le glissement horizontal doit rester à la page (#269).
  await glisser(ligne.x + 60, ligne.y + 10, 150);
  await expect(tiroirEquipes(page)).toBeVisible();
  await expect(canal(page, "#général")).toHaveCount(0);
  // Aussitôt après, pendant que le tiroir glisse encore, un glissement vers la gauche le referme.
  await glisser(300, 400, -150);
  await expect(tiroirEquipes(page)).toBeHidden();

  // Ouvert par un glissement rapide, le tiroir prend aussitôt le toucher suivant (#277). Sous
  // Android, l'élan de Chromium perdait ce toucher ; le Chromium des essais n'a pas cet élan :
  // l'essai ne vérifie que le parcours, l'appareil le reste.
  await glisser(ligne.x + 60, ligne.y + 10, 150);
  await tiroirEquipes(page).getByRole("button", { name: /^Projet Atlas/ }).tap();
  await expect(tiroirEquipes(page)).toBeHidden();
  await expect(titreCanaux(page)).toContainText("Projet Atlas");
});

test("onglets sans bandeau (#270) : un filet sous le titre dès que la liste défile, « Compte » à la hauteur des autres titres", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const transparent = "rgba(0, 0, 0, 0)";
  const tete = page.locator(".m-page .m-head");
  const liste = page.locator(".m-page .m-scroll");
  await expect(tete).toHaveCSS("border-bottom-color", transparent);
  await liste.evaluate((el) => el.scrollTo(0, 120));
  await expect.poll(() => liste.evaluate((el) => el.scrollTop)).toBeGreaterThan(0);
  await expect(tete).not.toHaveCSS("border-bottom-color", transparent);
  await liste.evaluate((el) => el.scrollTo(0, 0));
  await expect(tete).toHaveCSS("border-bottom-color", transparent);

  // La liste d'un autre onglet arrive en haut : pas de filet.
  await liste.evaluate((el) => el.scrollTo(0, 120));
  await expect(tete).not.toHaveCSS("border-bottom-color", transparent);
  await onglets(page).getByRole("button", { name: /^Fils/ }).tap();
  await expect(page.getByRole("heading", { level: 1, name: "Fils de discussion" })).toBeVisible();
  await expect(tete).toHaveCSS("border-bottom-color", transparent);

  // Sans sous-titre, « Compte » garde la place du titre des autres onglets.
  const hautDuTitre = () => page.locator(".m-page .m-head-title").evaluate((t) => t.getBoundingClientRect().top);
  const fils = await hautDuTitre();
  await onglets(page).getByRole("button", { name: /^Compte/ }).tap();
  await expect(page.getByRole("heading", { level: 1, name: "Compte" })).toBeVisible();
  expect(Math.abs((await hautDuTitre()) - fils)).toBeLessThanOrEqual(1);
});
