// Noms de canal lisibles en entier là où on choisit un canal (#1470, RGAA 10.4, 10.11 et 10.12) :
// « Aller à… », « Transférer » et « Parcourir les canaux ». Trois réglages les coupaient ou les
// recouvraient : un texte à 200 %, un écran de 320 px, et l'espacement du critère 10.12.
import type { Page } from "@playwright/test";
import { expect, immobile, ouvrirDemo, test } from "../outils";

const FENETRES: Record<string, (page: Page) => Promise<void>> = {
  "Aller à…": (page) => page.locator(".m-jump").tap(),
  "Transférer le message": async (page) => {
    await page.getByRole("button", { name: /^migration-tchap(,|$)/ }).first().tap();
    await page.locator(".m-channel .msg[data-id]").last().getByRole("button", { name: "Plus d’actions" }).focus();
    await page.keyboard.press("Enter");
    await page.locator(".m-sheet").getByRole("button", { name: "Transférer…" }).tap();
  },
  "Parcourir les canaux": (page) => page.getByRole("button", { name: "Parcourir les canaux" }).tap(),
};

const REGLAGES: Record<string, { largeur: number; style: string }> = {
  // La taille du texte du téléphone, que le WebKit des essais n'a pas : les textes de la liste, doublés.
  "texte à 200 %": {
    largeur: 375,
    style: ".switch-item > .ellipsis, .browse-row .btn { font-size: 28px !important } .switch-team { font-size: 24px !important } .browse-row > .grow { font-size: 28px !important }",
  },
  "écran de 320 px": { largeur: 320, style: "" },
  "espacement du texte": {
    largeur: 375,
    style: "* { line-height: 1.5 !important; letter-spacing: 0.12em !important; word-spacing: 0.16em !important }",
  },
};

/** Les noms coupés, ou recouverts par ce qui les suit sur leur ligne. */
const illisibles = (page: Page) =>
  page.locator(".switch-item, .browse-row").evaluateAll((lignes) =>
    lignes.flatMap((ligne) => {
      const cadre = ligne.querySelector<HTMLElement>(":scope > .ellipsis, :scope > .grow")!;
      const nom = cadre.matches(".switch-item > *") ? cadre : (cadre.firstElementChild as HTMLElement);
      const texte = document.createRange();
      texte.selectNodeContents(nom);
      const zones = [...texte.getClientRects()];
      const dit = `« ${nom.textContent} »`;
      if (nom.scrollWidth > nom.clientWidth + 1 || zones.some((z) => z.right > ligne.getBoundingClientRect().right)) return [`${dit} coupé`];
      const voisins = [...ligne.children].filter((e) => e !== cadre).map((e) => e.getBoundingClientRect());
      const touche = zones.some((z) =>
        voisins.some((v) => z.left < v.right - 1 && v.left < z.right - 1 && z.top < v.bottom - 1 && v.top < z.bottom - 1),
      );
      return touche ? [`${dit} recouvert`] : [];
    }),
  );

for (const [reglage, { largeur, style }] of Object.entries(REGLAGES))
  test(`${reglage} : chaque nom de canal se lit en entier (#1470)`, async ({ page, depart }) => {
    await page.setViewportSize({ width: largeur, height: 667 });
    for (const [nom, ouvrir] of Object.entries(FENETRES)) {
      await ouvrirDemo(page, depart);
      await ouvrir(page);
      await expect(page.locator(".overlay").locator(".switch-item, .browse-row").first(), nom).toBeVisible();
      if (reglage.startsWith("texte")) await page.evaluate(() => (document.documentElement.dataset.textScale = "large"));
      if (style) await page.addStyleTag({ content: style });
      await immobile(page);
      expect(await illisibles(page), nom).toEqual([]);
    }
  });
