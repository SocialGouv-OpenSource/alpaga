// Ordre des équipes dans la colonne de gauche (#1816), en mode démo : « Monter l'équipe » et
// « Descendre l'équipe » dans le menu de l'équipe ouverte, au clavier, ou en la glissant.
import type { Page } from "@playwright/test";
import { expect, guetter, immobile, ouvrirDemo, test } from "../outils";

const colonne = (page: Page) => page.getByRole("navigation", { name: "Équipes" });
const noms = (page: Page) =>
  colonne(page)
    .locator("[data-team]")
    .evaluateAll((boutons) => boutons.map((b) => b.getAttribute("title")));
const equipe = (page: Page, nom: string) => colonne(page).getByTitle(nom, { exact: true });

const DEPART = ["Autres canaux", "Direction du numérique", "Projet Atlas", "Communauté dev"];

async function choisir(page: Page, nom: string, choix: string) {
  const bouton = page.getByRole("navigation", { name: "Canaux" }).getByRole("button", { name: new RegExp(`^${nom}`) });
  await bouton.focus();
  await page.keyboard.press("Enter");
  const entree = page.getByRole("menu", { name: `Équipe ${nom}` }).getByRole("menuitem", { name: choix });
  await entree.focus();
  await page.keyboard.press("Enter");
  // Le menu se ferme, et le focus revient à son bouton.
  await expect(page.getByRole("menu")).toHaveCount(0);
  await expect(bouton).toBeFocused();
}

test("« Monter » et « Descendre » changent la place de l'équipe ouverte, au clavier (#1816)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const ordre = await noms(page);
  expect(ordre.filter((n) => n !== "Autres canaux")).toEqual(DEPART.slice(1));
  await equipe(page, "Projet Atlas").click();
  const annonces = await guetter(page.locator(".live-region"), ".sr-only");
  await choisir(page, "Projet Atlas", "Monter l’équipe");
  await expect.poll(async () => (await noms(page)).slice(-3)).toEqual(["Projet Atlas", "Direction du numérique", "Communauté dev"]);
  await expect.poll(annonces).toContain("Projet Atlas, équipe 1 sur 3");
  await expect(equipe(page, "Projet Atlas")).toHaveAttribute("aria-pressed", "true");

  // En tête : « Monter » reste dans le menu, sans effet. « Autres canaux » garde sa place.
  await page.getByRole("navigation", { name: "Canaux" }).getByRole("button", { name: /^Projet Atlas/ }).click();
  await expect(page.getByRole("menuitem", { name: "Monter l’équipe" })).toHaveAttribute("aria-disabled", "true");
  await page.keyboard.press("Escape");
  expect((await noms(page)).slice(0, -3)).toEqual(ordre.slice(0, -3));

  await choisir(page, "Projet Atlas", "Descendre l’équipe");
  await expect.poll(() => noms(page)).toEqual(ordre);
});

test("une équipe glissée prend la place montrée par le trait (#1816)", async ({ page, depart }) => {
  test.skip(!!process.env.ALPAGA_SANS_SESSION, "pas de session graphique sur ce runner : joué par « Glisser-déposer sur macOS »");
  await ouvrirDemo(page, depart);
  await immobile(page);
  const milieu = async (nom: string) => {
    const b = (await equipe(page, nom).boundingBox())!;
    return { x: b.x + b.width / 2, y: b.y + b.height / 2 };
  };
  const dev = await milieu("Communauté dev");
  const dn = await milieu("Direction du numérique");
  await page.mouse.move(dev.x, dev.y);
  await page.mouse.down();
  await page.mouse.move(dev.x, dev.y - 8, { steps: 4 });
  // Sous la moitié de « Direction du numérique » : après elle.
  await page.mouse.move(dn.x, dn.y + 10, { steps: 6 });
  // Playwright n'émet « dragover » qu'au mouvement suivant l'entrée dans la cible.
  await page.mouse.move(dn.x, dn.y + 11);
  await expect(colonne(page).locator(".drop-after")).toHaveCount(1);
  await page.mouse.up();
  await expect.poll(async () => (await noms(page)).slice(-3)).toEqual(["Direction du numérique", "Communauté dev", "Projet Atlas"]);
  await expect(colonne(page).locator(".drop-after, .drop-before, .dragging")).toHaveCount(0);
});
