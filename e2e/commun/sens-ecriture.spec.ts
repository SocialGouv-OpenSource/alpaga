// Sens d'écriture (#332) : un nom écrit de droite à gauche ne déplace le texte d'Alpaga
// sur aucune vue. #333 isole ces noms dans un `<bdi>`, et en essaie deux cas au pixel
// près (non-regression.spec.ts). Ici, chaque vue où un tel nom s'affiche est relevée en
// entier : tout texte qui contient une lettre de droite à gauche, ou un contrôle du sens
// d'écriture, doit être isolé, ou seul dans sa boîte. Les noms : celui de Salma, écrit
// en arabe dans #café (la démo), et #café lui-même, renommé « مقهى » pendant l'essai.
import type { Locator, Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const toucher = (cible: Locator, mobile: boolean) => (mobile ? cible.tap() : cible.click());

/** La conversation d'un canal : la zone principale au bureau, sa page au téléphone. */
const conversation = (page: Page, mobile: boolean, nom: RegExp) =>
  mobile ? page.getByRole("region", { name: nom }) : page.getByRole("main", { name: nom });

/**
 * Textes de `zone` qui peuvent déplacer le texte d'Alpaga sur leur ligne : une lettre
 * d'une écriture de droite à gauche (les plages de `needsIsolation`, src/lib/format.ts)
 * ou un contrôle du sens d'écriture, dans un texte ni isolé (`<bdi>`, `dir`,
 * `unicode-bidi: isolate`) ni seul dans sa boîte. Le texte des messages, écrit par les
 * autres, et celui des lecteurs d'écran ne comptent pas : seul leur aspect y change.
 */
async function nonIsoles(zone: Locator): Promise<string[]> {
  return zone.evaluate((racine) => {
    const risque = /[\p{Bidi_Control}֐-ࣿיִ-﷿ﹰ-﻿\u{10800}-\u{10fff}\u{1e800}-\u{1efff}]/u;
    const fautes: string[] = [];
    const marche = document.createTreeWalker(racine, NodeFilter.SHOW_TEXT);
    for (let n = marche.nextNode(); n; n = marche.nextNode()) {
      const texte = n.textContent ?? "";
      const parent = n.parentElement;
      if (!parent || !risque.test(texte)) continue;
      if (parent.closest(".msg-body, .sr-only, .live-region, [contenteditable]")) continue;
      if (parent.getClientRects().length === 0) continue;
      for (let el: Element | null = parent; el; el = el.parentElement) {
        const style = getComputedStyle(el);
        if (["isolate", "isolate-override", "plaintext"].includes(style.unicodeBidi)) break;
        if (style.display !== "inline" && style.display !== "contents") {
          const ligne = (el.textContent ?? "").trim();
          if (ligne.replace(texte.trim(), "").trim() !== "") fautes.push(`« ${texte.trim()} » dans « ${ligne.slice(0, 60)} »`);
          break;
        }
      }
    }
    return fautes;
  });
}

test("sens d'écriture : un nom en arabe isolé sur chaque vue (#332)", async ({ page, depart, isMobile }) => {
  await ouvrirDemo(page, depart);
  const corps = page.locator("body");

  // #café : le nom de Salma, à côté de l'heure de son message.
  await toucher(page.getByRole("button", { name: /^café(,|$)/ }), isMobile);
  const cafe = conversation(page, isMobile, /café/);
  await expect(cafe).toContainText("سلمى بن علي");
  expect(await nonIsoles(corps), "#café et le nom de Salma").toEqual([]);

  // Le canal renommé en arabe : sa rangée, son en-tête, sa présentation.
  await toucher(cafe.getByRole("button", { name: /^#café/ }), isMobile);
  await toucher(page.getByRole(isMobile ? "button" : "menuitem", { name: "Paramètres du canal" }), isMobile);
  const fenetre = page.getByRole("dialog", { name: "Paramètres du canal" });
  const nom = fenetre.getByRole("textbox", { name: /^Nom/ });
  await expect(nom).toBeEnabled();
  await nom.fill("مقهى");
  await toucher(fenetre.getByRole("button", { name: "Enregistrer" }), isMobile);
  await expect(fenetre).toBeHidden();
  const canal = conversation(page, isMobile, /مقهى/);
  await expect(canal).toBeVisible();
  expect(await nonIsoles(corps), "canal renommé « مقهى »").toEqual([]);

  if (isMobile) {
    // La liste des canaux, puis la recherche.
    await canal.getByRole("button", { name: "Retour aux canaux" }).tap();
    await expect(page.getByRole("button", { name: /^مقهى(,|$)/ })).toBeVisible();
    expect(await nonIsoles(corps), "liste des canaux").toEqual([]);
    const onglets = page.getByRole("navigation", { name: "Sections" });
    await onglets.getByRole("button", { name: "Rechercher", exact: true }).tap();
    await page.getByRole("complementary", { name: "Recherche" }).getByRole("searchbox").fill("croissants");
  } else {
    // « Aller à » : le canal renommé parmi les propositions, puis la recherche.
    await page.keyboard.press("ControlOrMeta+k");
    const allerA = page.getByRole("dialog", { name: "Aller à ou rechercher" });
    await expect(allerA.getByRole("combobox")).toBeFocused();
    await page.keyboard.type("مقه");
    await expect(allerA.getByRole("option", { name: /مقهى/ }).first()).toBeVisible();
    expect(await nonIsoles(corps), "« Aller à »").toEqual([]);
    await page.keyboard.press("Escape");
    await expect(allerA).toBeHidden();
    await page.keyboard.press("ControlOrMeta+k");
    await page.keyboard.type("croissants");
    await page.keyboard.press("ControlOrMeta+Enter");
  }
  // Un résultat : le nom de Salma, le canal et la date sur la même ligne.
  const resultat = page.getByRole("complementary", { name: "Recherche" }).locator(".result", { hasText: "croissants" });
  await expect(resultat).toBeVisible();
  expect(await nonIsoles(corps), "résultats de la recherche").toEqual([]);
});
