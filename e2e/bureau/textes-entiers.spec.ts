// Noms longs lisibles en entier sans souris (#1485, RGAA 10.4) : ce qu'on envoie, à qui, et ce
// qu'on ne lit en entier nulle part ailleurs. Fenêtre courante, puis 640 × 400 : 1280 × 800 à 200 %.
import type { Locator, Page } from "@playwright/test";
import { coupe, expect, joindre, ouvrirDemo, test } from "../outils";

const FICHIER = "compte-rendu-de-la-reunion-de-preparation-du-seminaire-de-direction-version-relue-et-corrigee";
const CANAL = "prestataires-du-programme-national-de-modernisation-des-outils-collaboratifs-des-agents-2027";
const OBJET = `Échanges sur la vie du service, ${"les dates à retenir et les personnes à contacter, ".repeat(6)}fin`;
const MOT = "déploiement-de-la-messagerie-dans-les-services-déconcentrés";
const NOM = "Camille-Alexandrine de la Villardière-Saint-Christophe du Val d’Argenteuil et de Montmorency-la-Forêt";
const PIXEL = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

const fenetre = (page: Page) => page.locator('[aria-modal="true"]').last();
const menuCanal = async (page: Page, entree: string) => {
  await page.getByTitle("Gérer le canal").press("Enter");
  await page.getByRole("menuitem", { name: entree }).press("Enter");
};
const menuCompte = async (page: Page, entree: string | RegExp) => {
  await page.getByRole("button", { name: /^Mon compte/ }).first().press("Enter");
  await page.getByRole("menuitem", { name: entree }).press("Enter");
};
/** Un nom de la démo, remplacé sur place par un nom long : seule la mise en page compte ici. */
const allonger = (nom: Locator) =>
  nom.evaluate((el, long) => {
    const textes = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
    textes.nextNode()!.textContent = long;
  }, NOM);

for (const [largeur, hauteur] of [
  [1280, 800],
  [640, 400],
] as const) {
  const taille = `${largeur} × ${hauteur}`;
  const entier = async (page: Page, texte: Locator, quoi: string) => {
    await page.setViewportSize({ width: largeur, height: hauteur });
    // Le texte remis en vue à chaque mesure : le contenu de la fenêtre peut se poser après coup
    // et redéfiler, et le nom repartirait sous un bord en overflow hidden sans jamais y revenir
    // (#1559). Un texte vraiment coupé en largeur reste coupé même déroulé.
    await expect
      .poll(async () => {
        await texte.scrollIntoViewIfNeeded();
        return coupe(texte);
      }, quoi)
      .toBe(false);
    await page.setViewportSize({ width: 1280, height: 800 });
  };

  test(`fichier : son nom entier avant et après l'envoi, dans « Fichiers » et en grand, ${taille} (#1485)`, async ({ page, depart }) => {
    await ouvrirDemo(page, depart);
    const nom = `${FICHIER}.png`;
    await joindre(page.locator('main input[type="file"]'), [
      { nom, type: "image/png", base64: PIXEL },
      { nom: `${FICHIER}.zip`, type: "application/zip" },
    ]);
    await entier(page, page.locator("main .composer-file .attachment-name", { hasText: ".zip" }), "joint à la saisie");
    // Deux noms sur plusieurs lignes ne poussent pas « Envoyer » sous le bas de la fenêtre.
    await page.setViewportSize({ width: largeur, height: hauteur });
    const envoyer = page.locator("main .composer").getByRole("button", { name: "Envoyer", exact: true });
    await expect.poll(() => envoyer.evaluate((b) => b.getBoundingClientRect().bottom)).toBeLessThanOrEqual(hauteur);
    await page.locator("main .composer textarea").press("Enter");
    await entier(page, page.locator("main .msg .attachment-name", { hasText: `${FICHIER}.zip` }), "carte du message");
    await menuCanal(page, "Fichiers");
    await entier(page, page.locator(".file-row-name", { hasText: nom }), "volet Fichiers");
    await page.getByRole("button", { name: `Voir ${nom}` }).press("Enter");
    await entier(page, page.locator(".viewer-who strong", { hasText: nom }), "image en grand");
  });

  test(`canal : son nom entier pour transférer, son objet entier pour le rejoindre, ${taille} (#1485)`, async ({ page, depart }) => {
    await ouvrirDemo(page, depart);
    await menuCanal(page, "Paramètres du canal");
    const nom = fenetre(page).getByRole("textbox", { name: "Nom", exact: true });
    await expect(nom).not.toHaveValue("");
    await nom.fill(CANAL);
    await fenetre(page).getByRole("textbox", { name: /^Description/ }).fill(OBJET);
    await fenetre(page).getByRole("button", { name: "Enregistrer" }).press("Enter");
    await expect(fenetre(page)).toBeHidden();

    await page.getByRole("button", { name: "Parcourir les canaux", exact: true }).first().press("Enter");
    await entier(page, fenetre(page).locator(".browse-info", { hasText: "Échanges sur la vie du service" }), "objet");
    await page.keyboard.press("Escape");

    await page.getByRole("navigation", { name: "Canaux" }).getByRole("button", { name: /^annonces(,|$)/ }).press("Enter");
    const message = page.locator("main .msg[data-id]").last();
    await message.hover();
    await message.getByRole("button", { name: "Plus d’actions" }).press("Enter");
    await page.getByRole("menuitem", { name: /^Transférer/ }).press("Enter");
    await entier(page, fenetre(page).getByRole("option").locator(".grow", { hasText: CANAL }), "destination");
  });

  test(`personnes et mots-clés : le nom entier, ${taille} (#1485)`, async ({ page, depart }) => {
    await ouvrirDemo(page, depart);
    await menuCanal(page, "Membres");
    const membre = page.locator("aside .member-name").first();
    await allonger(membre);
    await entier(page, membre, "membre");
    await page.keyboard.press("Escape");

    await menuCanal(page, "Inviter des personnes");
    await fenetre(page).locator("input").first().fill("nadia");
    const personne = fenetre(page).locator(".browse-row .full-text");
    await expect(personne.first()).toBeVisible();
    for (const ligne of [personne.first(), personne.last()]) {
      await allonger(ligne);
      await entier(page, ligne, "personne à inviter");
    }
    await page.keyboard.press("Escape");

    await menuCompte(page, /^Notifications/);
    const champ = fenetre(page).getByPlaceholder(/astreinte/);
    await champ.fill(MOT);
    await champ.press("Enter");
    await entier(page, fenetre(page).getByRole("list", { name: "Mots-clés suivis" }).getByText(MOT, { exact: true }), "mot-clé");
    await page.keyboard.press("Escape");

    await page.getByRole("main").getByRole("button", { name: "Karim Benali", exact: true }).first().press("Enter");
    await page.getByRole("button", { name: "Ignorer cette personne…" }).press("Enter");
    await page.getByRole("alertdialog").getByRole("button", { name: "Ignorer", exact: true }).press("Enter");
    await expect(page.getByRole("alertdialog")).toBeHidden();
    await menuCompte(page, "Mon compte");
    const ignoree = fenetre(page).getByRole("list", { name: "Personnes ignorées" }).locator(".full-text");
    await allonger(ignoree);
    await entier(page, ignoree, "personne ignorée");
  });
}

test("description d'un canal qu'on ne peut pas changer : elle se parcourt au clavier (#1485)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await page.getByRole("navigation", { name: "Canaux" }).getByRole("button", { name: /^annonces(,|$)/ }).press("Enter");
  await menuCanal(page, "Paramètres du canal");
  const description = fenetre(page).getByRole("textbox", { name: /^Description/ });
  await expect(description).toHaveValue("Annonces officielles");
  await expect(description).not.toBeEditable();
  await description.focus();
  await expect(description).toBeFocused();
});
