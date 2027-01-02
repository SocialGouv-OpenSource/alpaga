// Fermer un volet ou une fenêtre rend le focus au bouton qui l'a ouvert, sans faire défiler
// ce qui l'entoure : la liste des canaux garde sa place, même si ce bouton n'est plus à
// l'écran (#1417). ↓ repart de lui (#1920), et le navigateur ramène alors le focus à l'écran.
// Les volets s'ouvrent ici au clavier : sur Mac, un clic ne donne pas le focus à un bouton.
import type { Locator, Page } from "@playwright/test";
import { expect, immobile, ouvrirDemo, test } from "../outils";

// Une fenêtre basse : la liste des canaux dépasse, et ses premières entrées sortent de l'écran.
test.use({ viewport: { width: 1280, height: 420 } });

const canaux = (page: Page) => page.getByRole("navigation", { name: "Canaux" });
const liste = (page: Page) => page.locator(".side-scroll");
const entree = (page: Page, nom: string) => canaux(page).getByRole("button", { name: new RegExp(`^${nom}(,|$)`) });
const haut = (zone: Locator) => zone.evaluate((e) => Math.round(e.scrollTop));

/**
 * Descend la liste des canaux tout en bas, `bouton` hors de l'écran ; rend sa place. D'un coup, et
 * pas à la molette : sous Linux, WebKit anime ce défilement, et la place lue en route n'était pas
 * la dernière.
 */
async function descendre(page: Page, bouton: Locator) {
  await liste(page).evaluate((e) => e.scrollTo({ top: e.scrollHeight, behavior: "instant" }));
  await expect(bouton).not.toBeInViewport();
  await immobile(page);
  const place = await haut(liste(page));
  expect(place).toBeGreaterThan(100);
  return place;
}

for (const nom of ["Mentions", "Enregistrés", "Brouillons", "Rappels"]) {
  test(`fermer « ${nom} » laisse la liste des canaux à sa place`, async ({ page, depart }) => {
    await ouvrirDemo(page, depart);
    const bouton = entree(page, nom);
    const volet = page.getByRole("complementary", { name: nom });
    for (const fermer of ["à la souris", "avec Échap"]) {
      await bouton.press("Enter");
      await expect(volet).toBeVisible();
      const place = await descendre(page, bouton);
      if (fermer === "à la souris") await volet.getByRole("button", { name: "Fermer le panneau" }).click();
      else await page.keyboard.press("Escape");
      await expect(volet).toHaveCount(0);
      await expect(bouton).toBeFocused();
      await immobile(page);
      expect(await haut(liste(page)), fermer).toBe(place);
    }
    await page.keyboard.press("ArrowDown");
    await expect(bouton).not.toBeFocused();
    await expect(liste(page).locator(":focus")).toBeInViewport();
  });
}

test("fermer « Aller à… » laisse aussi la liste à sa place", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const bouton = entree(page, "Brouillons");
  await bouton.press("Enter");
  await expect(page.getByRole("complementary", { name: "Brouillons" })).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(bouton).toBeFocused();
  const place = await descendre(page, bouton);
  await page.keyboard.press("ControlOrMeta+k");
  const fenetre = page.getByRole("dialog");
  await expect(fenetre).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(fenetre).toHaveCount(0);
  await expect(bouton).toBeFocused();
  await immobile(page);
  expect(await haut(liste(page))).toBe(place);
});
