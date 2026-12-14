// Sélecteur d'emoji (#264), en mode démo, sur le bureau (Chromium, WebKit) et le téléphone
// (iPhone, Android) : recherche en français, insertion à la place du curseur, récents.
import type { Locator, Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const toucher = (cible: Locator, mobile: boolean) => (mobile ? cible.tap() : cible.click());

/** Ouvre #général et met le focus dans sa zone de saisie. */
async function saisieDeGeneral(page: Page, mobile: boolean) {
  await toucher(page.getByRole("button", { name: /^général(,|$)/ }), mobile);
  const zone = mobile ? page.getByRole("region", { name: "#général" }) : page.getByRole("main", { name: "#général" });
  const saisie = zone.getByRole("textbox", { name: "Message dans #général" });
  await toucher(saisie, mobile);
  return { zone, saisie };
}

test("sélecteur d'emoji : chercher « pouce », l'insérer, puis le retrouver dans les récents", async ({ page, depart, isMobile }) => {
  await ouvrirDemo(page, depart);
  const { zone, saisie } = await saisieDeGeneral(page, isMobile);
  await page.keyboard.type("Bravo ");
  const bouton = zone.getByRole("button", { name: "Insérer un emoji" });
  await toucher(bouton, isMobile);
  await expect(bouton).toHaveAttribute("aria-expanded", "true");
  const selecteur = page.getByRole("dialog", { name: "Emoji" });
  const recherche = selecteur.getByRole("combobox", { name: "Rechercher un emoji" });
  // Au bureau, la recherche a le focus ; au téléphone, le clavier cacherait la grille.
  if (isMobile) await recherche.tap();
  else await expect(recherche).toBeFocused();
  await page.keyboard.type("pouce");
  const premier = selecteur.getByRole("option").first();
  await expect(premier).toHaveAccessibleName("pouce vers le haut");
  // 🤏 (Emoji 12) aussi, après : un témoin gris (♟️) cachait sur Mac les emojis d’Emoji 11 et après.
  await expect(selecteur.getByRole("option", { name: "pouce et index rapprochés" })).toBeVisible();
  await expect(selecteur.getByRole("status")).toHaveText(/^\d+ emojis? trouvés?$/);
  await page.keyboard.press("Enter");
  await expect(selecteur).toBeHidden();
  await expect(saisie).toHaveValue("Bravo 👍");

  // À la réouverture, l'emoji est en tête, dans « Récents ».
  await toucher(bouton, isMobile);
  await expect(selecteur.getByRole("group", { name: "Récents" }).getByRole("option", { name: "pouce vers le haut" })).toBeVisible();
  if (isMobile) {
    // Un appui ailleurs le ferme.
    await saisie.tap();
    await expect(selecteur).toBeHidden();
  } else {
    // Au clavier : la flèche du bas passe à la ligne suivante, Échap ferme et rend le focus.
    await expect(recherche).toBeFocused();
    await page.keyboard.press("ArrowDown");
    await expect(recherche).toHaveAttribute("aria-activedescendant", /.+/);
    await page.keyboard.press("Escape");
    await expect(selecteur).toBeHidden();
    await expect(saisie).toBeFocused();
    await expect(bouton).toHaveAttribute("aria-expanded", "false");
  }
});

test("sélecteur d'emoji : un clic sur un emoji l'insère à la place du curseur", async ({ page, depart, isMobile }) => {
  await ouvrirDemo(page, depart);
  const { zone, saisie } = await saisieDeGeneral(page, isMobile);
  await page.keyboard.type("ab");
  await page.keyboard.press("ArrowLeft");
  await toucher(zone.getByRole("button", { name: "Insérer un emoji" }), isMobile);
  const selecteur = page.getByRole("dialog", { name: "Emoji" });
  await toucher(selecteur.getByRole("button", { name: "Smileys et émotions" }), isMobile);
  await toucher(selecteur.getByRole("option", { name: "visage rieur", exact: true }), isMobile);
  await expect(selecteur).toBeHidden();
  await expect(saisie).toHaveValue("a😀b");
});
