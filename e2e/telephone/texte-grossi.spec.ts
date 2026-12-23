// Texte grossi par le système (#953, #1003, RGAA 10.4) : textsize.ts fait suivre au texte le
// réglage du téléphone, jusqu'à 200 %. Le WebKit des essais n'a ni Dynamic Type ni
// -webkit-text-size-adjust : les deux premiers essais doublent chaque texte à la main, sauf ce
// que mobile.css garde à sa taille, puis rien ne doit déborder ni être rogné. Chromium, lui,
// grossit comme la WebView d'Android : les derniers essais passent par le vrai chemin, avec
// un pont d'Android simulé.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

/** Ce que mobile.css garde à sa taille (`-webkit-text-size-adjust: 100%`). */
const GARDE =
  ".avatar, .m-team-avatar, .room-image, .readers, .fmt-toggle, .m-tabbar, .m-sheet-reactions, .emoji-cell, .emoji-groups, .emoji-tone";

/** Double la taille de chaque texte affiché, comme le ferait iOS à 200 %. */
async function doublerLeTexte(page: Page) {
  await page.evaluate((garde) => {
    document.documentElement.dataset.textScale = "large";
    const tailles = [...document.body.querySelectorAll<HTMLElement>("*")]
      .filter((el) => !el.closest(garde))
      .map((el) => [el, parseFloat(getComputedStyle(el).fontSize)] as const);
    for (const [el, taille] of tailles) el.style.setProperty("font-size", `${taille * 2}px`, "important");
  }, GARDE);
}

/** Les éléments de `selecteur` dont le texte dépasse de leur boîte, en hauteur, ou de l'écran, en largeur. */
async function debordements(page: Page, selecteur: string): Promise<string[]> {
  return page.evaluate((selecteur) => {
    const largeur = document.documentElement.clientWidth;
    return [...document.querySelectorAll<HTMLElement>(selecteur)].flatMap((el) => {
      const boite = el.getBoundingClientRect();
      const nom = (el.textContent ?? "").trim().slice(0, 30);
      if (boite.right > largeur + 1) return [`« ${nom} » sort de l'écran`];
      if (el.scrollHeight > el.clientHeight + 1) return [`« ${nom} » rogné en hauteur`];
      return [];
    });
  }, selecteur);
}

test("liste des canaux : le champ « Aller à » grandit avec son texte", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await expect(page.getByRole("region", { name: "Canaux" })).toBeVisible();
  await doublerLeTexte(page);
  expect(await debordements(page, ".m-jump")).toEqual([]);
});

test("« Apparence » : les trois thèmes restent dans l'écran", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await page.getByRole("navigation", { name: "Sections" }).getByRole("button", { name: /^Compte/ }).tap();
  await page.getByRole("region", { name: "Compte" }).getByRole("button", { name: "Apparence" }).tap();
  const fenetre = page.getByRole("dialog", { name: "Apparence" });
  await expect(fenetre).toBeVisible();
  await doublerLeTexte(page);
  expect(await debordements(page, ".theme-option")).toEqual([]);
});

/** Le pont d'Android, simulé : l'échelle de police du téléphone, que l'essai peut changer. */
async function pontAndroid(page: Page, echelle: number) {
  await page.addInitScript((echelle) => {
    const w = window as unknown as { __echelle: number };
    w.__echelle = echelle;
    Object.assign(window, {
      AlpagaAndroid: {
        insets: () => JSON.stringify({ top: 0, right: 0, bottom: 0, left: 0, ime: false }),
        systemBars: () => undefined,
        fontScale: () => w.__echelle,
      },
    });
  }, echelle);
}

/** Comme MainActivity quand la police change dans les Réglages, Alpaga ouvert. */
const changerPolice = (page: Page, echelle: number) =>
  page.evaluate((echelle) => {
    (window as unknown as { __echelle: number }).__echelle = echelle;
    window.dispatchEvent(new Event("alpaga-police"));
  }, echelle);

/** Taille affichée, en pixels, du premier texte de `selecteur`. */
const taille = (page: Page, selecteur: string) =>
  page
    .locator(selecteur)
    .first()
    .evaluate((el) => parseFloat(getComputedStyle(el).fontSize));

test("Android : le texte suit la police du téléphone, aussi quand elle change (#1003)", async ({
  page,
  depart,
  browserName,
}) => {
  test.skip(browserName !== "chromium", "la WebView d'Android, donc Chromium");
  await pontAndroid(page, 1);
  await ouvrirDemo(page, depart);
  const texte = await taille(page, ".m-jump");
  const onglet = await taille(page, ".m-tab-label");
  const initiales = await taille(page, ".m-team-avatar");

  await changerPolice(page, 2);
  await expect.poll(() => taille(page, ".m-jump")).toBeCloseTo(texte * 2);
  // Ce qui est dessiné dans une case fixe garde sa taille.
  expect(await taille(page, ".m-tab-label")).toBeCloseTo(onglet);
  expect(await taille(page, ".m-team-avatar")).toBeCloseTo(initiales);
  expect(await debordements(page, ".m-jump, .m-tab-label, .m-team-avatar")).toEqual([]);

  await changerPolice(page, 1);
  await expect.poll(() => taille(page, ".m-jump")).toBeCloseTo(texte);
});

test("Android : police déjà grande au lancement, « Apparence » tient dans l'écran (#1003)", async ({
  page,
  depart,
  browserName,
}) => {
  test.skip(browserName !== "chromium", "la WebView d'Android, donc Chromium");
  await pontAndroid(page, 2);
  await ouvrirDemo(page, depart);
  await expect(page.locator("html")).toHaveAttribute("data-text-scale", "large");
  await page.getByRole("navigation", { name: "Sections" }).getByRole("button", { name: /^Compte/ }).tap();
  await page.getByRole("region", { name: "Compte" }).getByRole("button", { name: "Apparence" }).tap();
  await expect(page.getByRole("dialog", { name: "Apparence" })).toBeVisible();
  expect(await debordements(page, ".theme-option")).toEqual([]);
});
