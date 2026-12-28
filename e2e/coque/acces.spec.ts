// Le PARC au clavier, agrandi, et sur un écran que l'on touche aussi (#1307) : la place gardée quand
// le panneau se refait, un seul ordre, l'intitulé du champ, et la taille des cibles.

import { type Locator, type Page } from "@playwright/test";
import { expect, focus, test } from "./outils";
import { DEMO, GRAND_MUR, accorder, champ, etat, lus, ouvrirParc, panneau, rendre, tuile } from "./parc-page";

const FORET = DEMO.filter((p) => p.departement === "Forêt").map((p) => p.nom);
/** Des produits de plus en tête de la forêt : tous les rangs changent. */
const plus = (n: number, sans = "") =>
  lus([...Array.from({ length: n }, (_, i) => ({ nom: `Neuf ${i}`, departement: "Forêt", phase: 0, audience: 0 })), ...DEMO.filter((p) => p.nom !== sans)]);
const dansLePanneau = (page: Page, nom: string | RegExp) => panneau(page).getByRole("button", { name: nom });
const option = (page: Page, nom: string) => dansLePanneau(page, new RegExp(`^\\d+\\. ${nom},`));
const departement = async (page: Page, nom: string) => {
  await page.locator("#departements").getByRole("button", { name: new RegExp(`^${nom},`) }).focus();
  await page.keyboard.press("Enter");
};
/** Donne le focus sans défiler. WebKit défile après coup : il effacerait le défilement posé ensuite (#1399). */
const atteindre = (bouton: Locator) => bouton.evaluate((el: HTMLElement) => el.focus({ preventScroll: true }));
const defilement = (page: Page) => panneau(page).evaluate((el) => el.scrollTop);

test.beforeEach(({ page }) => page.emulateMedia({ reducedMotion: "reduce" }));

test("la relecture refait la liste ouverte : le même produit garde le focus, et le défilement ne bouge pas", async ({ page }) => {
  await page.setViewportSize({ width: 1000, height: 420 });
  await ouvrirParc(page, lus(DEMO));
  await departement(page, "Forêt");
  const dernier = FORET.at(-1)!;
  await atteindre(option(page, dernier));
  await panneau(page).evaluate((el) => (el.scrollTop = 60));
  expect(await defilement(page)).toBe(60);
  await rendre(page, plus(1));
  await expect(panneau(page)).toContainText(`${FORET.length + 1} produits`);
  await expect(option(page, dernier)).toBeFocused();
  expect(await defilement(page)).toBe(60);
  // Poussé à la page d'après, le produit y est suivi, et se voit.
  await rendre(page, plus(13 - FORET.length));
  await expect(panneau(page)).toContainText("Page 2 sur 2");
  await expect(option(page, dernier)).toBeFocused();
  await expect(option(page, dernier)).toBeInViewport({ ratio: 0.9 });
  // Il n'y est plus : le focus reste dans le panneau.
  await rendre(page, plus(1, dernier));
  await expect(panneau(page)).toBeFocused();
});

test("la relecture refait la fiche ouverte : le bouton atteint garde le focus, et le défilement ne bouge pas", async ({ page }) => {
  await page.setViewportSize({ width: 1000, height: 300 });
  await ouvrirParc(page, lus(DEMO));
  await departement(page, "Forêt");
  await option(page, FORET[1]).focus();
  await page.keyboard.press("Enter");
  let n = 0;
  for (const nom of [/Suivant/, /Précédent/, /Remonter d’un niveau/]) {
    await atteindre(dansLePanneau(page, nom));
    await panneau(page).evaluate((el) => (el.scrollTop = 40));
    expect(await defilement(page)).toBe(40);
    await rendre(page, plus(++n));
    await expect(panneau(page)).toHaveAccessibleName(FORET[1]);
    await expect(panneau(page)).toContainText(`Produit ${n + 2} sur ${FORET.length + n}`);
    await expect(dansLePanneau(page, nom)).toBeFocused();
    expect(await defilement(page)).toBe(40);
  }
  // Son produit n'y est plus : la liste le remplace, et le panneau a le focus.
  await rendre(page, plus(1, FORET[1]));
  await expect(panneau(page)).toHaveAccessibleName("Forêt");
  await expect(panneau(page)).toBeFocused();
});

test("« Précédent » et « Suivant » gardent le focus, d'une fiche à l'autre et d'une page à l'autre", async ({ page }) => {
  await ouvrirParc(page, GRAND_MUR);
  await tuile(page, "Gué 2").first().focus();
  await page.keyboard.press("Enter");
  // Ouverte depuis sa tuile, la fiche a le focus.
  await expect(panneau(page)).toBeFocused();
  for (const nom of [/Suivant/, /Précédent/]) {
    await dansLePanneau(page, nom).focus();
    for (let i = 0; i < 2; i++) {
      const avant = await etat(page).textContent();
      await page.keyboard.press("Enter");
      await expect(etat(page)).not.toHaveText(avant!);
      await expect(dansLePanneau(page, nom)).toBeFocused();
      await expect(dansLePanneau(page, nom)).toBeInViewport({ ratio: 1 });
    }
  }
  await page.keyboard.press("Escape");
  await expect(tuile(page, "Gué 2").first()).toBeFocused();
  await departement(page, "D1");
  for (const [nom, dit] of [[/Suivant/, "page 2 sur 4"], [/Précédent/, "page 1 sur 4"]] as const) {
    await dansLePanneau(page, nom).focus();
    await page.keyboard.press("Enter");
    await expect(etat(page)).toContainText(dit);
    await expect(dansLePanneau(page, nom)).toBeFocused();
  }
});

test("de la fiche à la liste, le focus revient au produit quitté, même sur une autre page", async ({ page }) => {
  await ouvrirParc(page, lus(DEMO));
  await departement(page, "Forêt");
  await option(page, FORET[3]).focus();
  await page.keyboard.press("Enter");
  await expect(panneau(page)).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(option(page, FORET[3])).toBeFocused();
  // Par le bouton, après « Suivant » : le produit quitté, pas celui par où l'on était entré.
  await page.keyboard.press("Enter");
  await dansLePanneau(page, /Suivant/).focus();
  await page.keyboard.press("Enter");
  await dansLePanneau(page, /Remonter d’un niveau/).focus();
  await page.keyboard.press("Enter");
  await expect(option(page, FORET[4])).toBeFocused();
  // Le premier, puis « Précédent » : le dernier, à la seconde page de la liste.
  await rendre(page, plus(13 - FORET.length));
  await option(page, "Neuf 0").focus();
  await page.keyboard.press("Enter");
  await dansLePanneau(page, /Précédent/).focus();
  await page.keyboard.press("Enter");
  await page.keyboard.press("Escape");
  await expect(panneau(page)).toContainText("Page 2 sur 2");
  await expect(option(page, FORET.at(-1)!)).toBeFocused();
});

test("le champ garde un intitulé quand son texte d'attente s'efface", async ({ page }) => {
  await ouvrirParc(page);
  await champ(page).fill("dune");
  await expect(champ(page)).toHaveAttribute("title", "Commande ou nom de produit");
  await expect(champ(page)).toHaveAccessibleName("Commande ou nom de produit");
});

for (const [quoi, width, height, donnees] of [
  ["large", 1600, 900, undefined],
  ["étroite", 700, 700, undefined],
  ["à 200 % dans une petite fenêtre", 480, 360, undefined],
  ["très étroite, un grand mur", 320, 560, GRAND_MUR],
] as const)
  test(`page ${quoi} : l'en-tête se parcourt dans l'ordre où il se lit`, async ({ page, suivant }) => {
    await page.setViewportSize({ width, height });
    await ouvrirParc(page, donnees);
    await page.locator("#accueil").focus();
    const suite: { nom: string; x: number; droite: number; haut: number; bas: number }[] = [];
    for (;;) {
      suite.push(
        await page.evaluate(() => {
          const r = document.activeElement!.getBoundingClientRect();
          return { nom: document.activeElement!.id || document.activeElement!.textContent!, x: r.left, droite: r.right, haut: r.top + scrollY, bas: r.bottom + scrollY };
        }),
      );
      if ((await focus(page)) === "Aide et exemples") break;
      expect(suite.length).toBeLessThan(20);
      await page.keyboard.press(suivant);
    }
    expect(suite.length).toBeGreaterThan(5);
    // Chacun est à droite du précédent, ou sur une ligne plus bas.
    const aRebours = suite.slice(1).filter((ici, i) => ici.x < suite[i].droite - 1 && ici.haut < suite[i].bas - 1);
    expect(aRebours.map(({ nom }) => nom)).toEqual([]);
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
  });

test("une souris et un écran tactile : des cibles de 44 px, et rien d'autre ne change", async ({ page }) => {
  await ouvrirParc(page);
  const textes = () => page.locator("#etat, #plein, #accueil").allTextContents();
  const avant = await textes();
  // Aucun moteur ne sait se dire « souris, et écran tactile aussi ». On lui fait répondre oui à
  // cette seule question, dans la feuille comme dans le script : une souris y est toujours.
  await page.addInitScript(() => {
    const lire = window.matchMedia.bind(window);
    window.matchMedia = (question) => lire(question.replace(/any-pointer:\s*coarse/, "any-pointer: fine"));
  });
  const feuille = await page.evaluate(() => fetch("parc.css").then((reponse) => reponse.text()));
  const body = feuille.replace(/any-pointer:\s*coarse/g, "any-pointer:fine");
  await page.route("**/parc.css", (route) => route.fulfill({ contentType: "text/css; charset=utf-8", body }));
  const petites = () =>
    page.evaluate(() =>
      [...document.querySelectorAll<HTMLElement>("button, input")]
        .filter((el) => el.getClientRects().length && !el.closest("[inert]"))
        .map((el) => [el.id || el.getAttribute("aria-label") || el.textContent, el.getBoundingClientRect()] as const)
        .filter(([, r]) => Math.min(r.width, r.height) < 43.9)
        .map(([nom, r]) => `${nom} ${r.width} × ${r.height}`),
    );
  for (const [width, height] of [[1280, 720], [1920, 1080]]) {
    await page.setViewportSize({ width, height });
    await page.reload();
    await expect(page.locator("html")).toHaveAttribute("data-pret", "oui");
    expect(await petites()).toEqual([]);
    // Le mur a compté cette hauteur : il choisit sa taille de texte pour tenir à l'écran.
    const mur = () => page.locator("#mur").evaluate((el) => ({ deborde: el.scrollHeight > el.clientHeight + 1, texte: getComputedStyle(el).fontSize }));
    const ici = await mur();
    expect(ici.deborde).toBe(false);
    // Le plein écran veut les mêmes cibles : le mur y a le même texte.
    await accorder(page, true);
    expect(await mur()).toEqual(ici);
    await accorder(page, false);
    expect(await textes()).toEqual(avant);
    // Une souris est là : la commande faite, le champ garde le focus.
    await champ(page).fill("dune");
    await page.locator("#valider").click();
    await expect(champ(page)).toBeFocused();
    expect(await petites()).toEqual([]);
  }
});
