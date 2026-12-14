// Cibles tactiles au téléphone (#321) : Apple recommande 44 × 44 pt, Android 48 × 48 dp.
// Dans la barre de mise en forme comme dans les catégories du sélecteur d'emoji, dix
// cibles de 44 px ne tiennent pas dans la largeur d'un téléphone. Elles font donc 44 px de
// haut et se partagent toute la largeur, jusqu'à 44 px chacune. Le fond de la cible
// touchée garde la taille d'avant : il ne couvre que son contenu.

import type { Locator, Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

/**
 * Attend la fin des animations de la page, puis deux images. On mesure et on touche une
 * cible immobile : sous charge, Playwright peut la croire arrêtée entre deux images d'une
 * animation, et le toucher tomberait à côté.
 */
async function immobile(page: Page) {
  await page.evaluate(async () => {
    await Promise.all(
      document
        .getAnimations()
        .filter((a) => a.effect?.getComputedTiming().endTime !== Infinity)
        .map((a) => a.finished.catch(() => undefined)),
    );
    await new Promise((fin) => requestAnimationFrame(() => requestAnimationFrame(fin)));
  });
}

async function ouvrirGeneral(page: Page) {
  await page.getByRole("button", { name: "général", exact: true }).tap();
  const canal = page.getByRole("region", { name: "#général" });
  await expect(canal).toBeVisible();
  // La page glisse depuis la droite : on mesure une fois arrivée.
  await immobile(page);
  return canal;
}

/** Boutons affichés de `zone` : leur boîte, et celle du fond qu'on voit au toucher. */
async function boutons(zone: Locator) {
  return zone.getByRole("button").evaluateAll((liste) =>
    liste
      .map((b) => {
        const r = b.getBoundingClientRect();
        const s = getComputedStyle(b);
        const px = (v: string) => parseFloat(v);
        return {
          nom: b.getAttribute("aria-label") ?? "",
          l: r.width,
          h: r.height,
          gauche: r.left,
          droite: r.right,
          fond: s.backgroundClip,
          contenu: [
            Math.round(r.width - px(s.paddingLeft) - px(s.paddingRight)),
            Math.round(r.height - px(s.paddingTop) - px(s.paddingBottom)),
          ],
        };
      })
      .filter((b) => b.l > 0),
  );
}

test("barre de mise en forme : 44 px de haut, toute la largeur partagée, « Envoyer » en 44 × 44 (#321)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  const canal = await ouvrirGeneral(page);
  const barre = canal.getByRole("toolbar", { name: "Mise en forme" });
  const liste = await boutons(barre);
  const envoyer = liste.at(-1);
  // Le carré violet qu'on voit reste de 32 px.
  expect(envoyer).toMatchObject({ nom: "Envoyer", l: 44, h: 44, fond: "content-box", contenu: [32, 32] });
  const autres = liste.slice(0, -1);
  expect(autres.map((b) => b.nom)).toEqual([
    "Gras",
    "Italique",
    "Barré",
    "Lien",
    "Code",
    "Liste à puces",
    "Liste numérotée",
    "Insérer un emoji",
    "Mentionner quelqu’un",
  ]);
  for (const b of autres) {
    expect(b.h, b.nom).toBe(44);
    // 36 px sur l'iPhone 15, 38 sous Android (Pixel 7) ; 28 avant.
    expect(b.l, b.nom).toBeGreaterThanOrEqual(36);
    expect(b.fond, b.nom).toBe("content-box");
  }
  // Aucune place perdue : le dernier bouton touche « Envoyer ».
  expect(envoyer!.gauche - autres.at(-1)!.droite).toBeLessThan(1);
  // Un toucher en haut de la cible, hors du bouton d'avant (28 × 32), compte. Pas dans un
  // coin : un coin arrondi ne reçoit pas le toucher.
  const emoji = autres.find((b) => b.nom === "Insérer un emoji");
  await barre.getByRole("button", { name: "Insérer un emoji" }).tap({ position: { x: emoji!.l / 2, y: 2 } });
  await expect(page.getByRole("dialog", { name: "Emoji" })).toBeVisible();
});

test("sélecteur d'emoji : catégories de 44 px de haut, toute la largeur partagée, recherche sur toute la hauteur du champ (#321)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  const canal = await ouvrirGeneral(page);
  await canal.getByRole("button", { name: "Insérer un emoji" }).tap();
  const selecteur = page.getByRole("dialog", { name: "Emoji" });
  await expect(selecteur).toBeVisible();
  // La liste des emojis se charge à part, la première fois : tant qu'elle n'est pas là, une
  // catégorie n'a pas de grille où mener. La feuille monte depuis le bas : on mesure et on
  // touche une fois arrivée.
  await expect(selecteur.getByRole("listbox", { name: "Emoji" })).toBeVisible();
  await immobile(page);
  const categories = await boutons(selecteur);
  expect(categories).toHaveLength(9);
  for (const c of categories) {
    expect(c.h, c.nom).toBe(44);
    // 40 px sur l'iPhone 15, 42 sous Android (Pixel 7) ; 30 avant.
    expect(c.l, c.nom).toBeGreaterThanOrEqual(40);
    expect(c.fond, c.nom).toBe("content-box");
    expect(c.contenu[1], c.nom).toBe(30);
  }
  // Un toucher en bas de la catégorie, hors du bouton d'avant (30 × 30), y mène.
  await selecteur.getByRole("button", { name: "Drapeaux" }).tap({ position: { x: categories[8].l / 2, y: 42 } });
  await expect(selecteur.getByRole("group", { name: "Drapeaux" })).toBeInViewport();
  const recherche = selecteur.getByRole("combobox", { name: "Rechercher un emoji" });
  expect((await recherche.boundingBox())?.height).toBeGreaterThanOrEqual(32);
});
