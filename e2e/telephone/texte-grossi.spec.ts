// Texte grossi par le système (#953, RGAA 10.4) : sur iPhone, textsize.ts fait suivre au texte
// le réglage Dynamic Type, jusqu'à 200 %. Les navigateurs d'essai n'ont ni Dynamic Type ni
// -webkit-text-size-adjust : ici, chaque texte est doublé à la main, sauf ce que mobile.css
// garde à sa taille, puis rien ne doit déborder ni être rogné.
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
