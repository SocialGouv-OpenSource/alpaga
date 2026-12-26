// Le contour d'une tuile du PARC se voit en entier, jusqu'aux bords du mur (#1402).

import { type Page } from "@playwright/test";
import { expect, test } from "./outils";
import { DEMO, GRAND_MUR, accorder, lus, ouvrirParc, panneau } from "./parc-page";

const finir = (page: Page) => page.evaluate(() => Promise.all(document.getAnimations().map((a) => a.finished.catch(() => {}))));

/** Les tuiles des quatre coins du mur, par leur rang. */
const coins = (page: Page) =>
  page.locator("#mur").evaluate((mur) => {
    const places = [...mur.querySelectorAll(".tuile")].map((el) => el.getBoundingClientRect());
    const rang = (note: (r: DOMRect) => number) => places.reduce((m, r, i) => (note(r) < note(places[m]) ? i : m), 0);
    return [...new Set([rang((r) => 9 * r.top + r.left), rang((r) => 9 * r.top - r.right), rang((r) => r.left - 9 * r.bottom), rang((r) => -r.right - 9 * r.bottom)])];
  });

/** Ce que chaque bord du mur coupe de cette tuile et de son contour, en pixels ; zéro si tout se voit. */
const coupe = (page: Page, rang: number) =>
  page.locator("#mur").evaluate((mur, rang) => {
    const tuile = mur.querySelectorAll<HTMLElement>(".tuile")[rang];
    const [r, m, style] = [tuile.getBoundingClientRect(), mur.getBoundingClientRect(), getComputedStyle(tuile)];
    const trait = style.outlineStyle === "none" ? 0 : parseFloat(style.outlineWidth) + parseFloat(style.outlineOffset);
    // Le contour grandit avec la tuile.
    const bord = (trait * r.width) / tuile.offsetWidth;
    const manque = (n: number) => Math.max(0, Math.round(n * 10) / 10);
    const droite = Math.min(m.left + mur.clientLeft + mur.clientWidth, document.documentElement.clientWidth);
    return {
      trait,
      haut: manque(Math.max(m.top, 0) - r.top + bord),
      gauche: manque(Math.max(m.left, 0) - r.left + bord),
      bas: manque(r.bottom + bord - Math.min(m.top + mur.clientHeight, innerHeight)),
      droite: manque(r.right + bord - droite),
    };
  }, rang);
/** Ce qui déborde, donc défile : le mur, en hauteur ; la page, en largeur. */
const defile = (page: Page) =>
  page.locator("#mur").evaluate((el) => ({ mur: el.scrollHeight > el.clientHeight, page: document.documentElement.scrollWidth > innerWidth }));
const ENTIER = { haut: 0, gauche: 0, bas: 0, droite: 0 };

const FENETRES = [[1280, 800], [1920, 1080], [3440, 1440]] as const;
// Assez de produits pour que le mur défile, même dans la plus grande fenêtre.
const TRES_GRAND = { ...GRAND_MUR, produits: Array.from({ length: 5 }, () => GRAND_MUR.produits).flat() };
// Le mur ordinaire, un mur qui défile, et quelques tuiles, donc très grandes.
const MURS = { ordinaire: lus(DEMO), "qui défile": TRES_GRAND, "de six produits": lus(DEMO.slice(0, 6)) };

for (const [width, height] of FENETRES)
  test.describe(`${width} × ${height}`, () => {
    test.use({ viewport: { width, height } });

    for (const reduites of [false, true])
      for (const plein of [false, true])
        test(`le contour d'une tuile se voit en entier aux quatre coins, ${plein ? "en plein écran" : "en fenêtre"}${reduites ? ", animations réduites" : ""}`, async ({ page }) => {
          await page.emulateMedia({ reducedMotion: reduites ? "reduce" : "no-preference" });
          for (const [nom, donnees] of Object.entries(MURS)) {
            await page.unrouteAll();
            await ouvrirParc(page, donnees);
            if (plein) await accorder(page, true);
            // Le mur se règle encore un peu après l'ouverture, quand l'en-tête a pris sa place.
            const enTrop = { mur: nom === "qui défile", page: false };
            await expect.poll(() => defile(page), { message: `mur ${nom}` }).toEqual(enTrop);
            for (const rang of await coins(page)) {
              await page.locator("#mur .tuile").nth(rang).focus();
              await finir(page);
              await expect.poll(() => coupe(page, rang), { message: `mur ${nom}, tuile ${rang}` }).toEqual({ trait: 5, ...ENTIER });
            }
            // Une tuile qui grandit ne fait défiler ni le mur ni la page.
            expect(await defile(page), `mur ${nom}`).toEqual(enTrop);
          }
        });

    test("la tuile choisie et le cadre qui en part se voient en entier, aux quatre coins", async ({ page }) => {
      await ouvrirParc(page, lus(DEMO));
      await accorder(page, true);
      for (const rang of await coins(page)) {
        await page.locator("#mur .tuile").nth(rang).focus();
        await finir(page);
        await page.keyboard.press("Enter");
        // Le cadre, là où il est tout à fait opaque.
        const dehors = await page.locator("#cible").evaluate((el) => {
          const [a] = el.getAnimations();
          a.pause();
          a.currentTime = 0.45 * 420;
          const [r, trait] = [el.getBoundingClientRect(), parseFloat(getComputedStyle(el).outlineWidth)];
          a.finish();
          return Math.max(0, trait - r.left, trait - r.top, r.right + trait - innerWidth, r.bottom + trait - innerHeight);
        });
        expect(dehors, `tuile ${rang}`).toBe(0);
        await expect(page.locator("#mur .tuile").nth(rang)).toHaveClass(/choisie/);
        await finir(page);
        expect(await coupe(page, rang), `tuile ${rang}`).toMatchObject(ENTIER);
        await page.keyboard.press("Escape");
        await expect(panneau(page)).toBeHidden();
      }
    });
  });
