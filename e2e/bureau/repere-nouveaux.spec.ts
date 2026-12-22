// Repère « Nouveaux messages » (#358) : à l'ouverture d'un salon non lu, une ligne rouge
// se pose avant le premier message arrivé depuis la dernière lecture. La démo simule le
// repère que donne le moteur (#366) : dans #équipe-produit, les deux derniers messages sont
// nouveaux. Quitter le salon avance la position lue : à la visite suivante, plus de ligne.
import type { Page } from "@playwright/test";
import { expect, listesMalFormees, ouvrirDemo, test } from "../outils";

const canaux = (page: Page) => page.getByRole("navigation", { name: "Canaux" });
const ligne = (page: Page) => page.getByRole("main").getByRole("separator", { name: "Nouveaux messages" });
const ouvrir = (page: Page, nom: string) => canaux(page).getByRole("button", { name: new RegExp(`^${nom}(,|$)`) }).click();

async function hauteur(page: Page, texte: string) {
  const boite = await page.getByRole("main").getByText(texte).first().boundingBox();
  if (!boite) throw new Error(`« ${texte} » invisible`);
  return boite.y;
}

test("salon non lu : la ligne précède le premier nouveau message, puis s'efface une fois tout lu", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await ouvrir(page, "équipe-produit");
  await expect(ligne(page)).toBeVisible();
  await expect(ligne(page)).toHaveText("Nouveaux messages");
  // Entre le dernier message lu (08:55) et le premier nouveau (09:02).
  const y = (await ligne(page).boundingBox())?.y ?? 0;
  expect(y).toBeGreaterThan(await hauteur(page, "Démo vendredi 14 h"));
  expect(y).toBeLessThan(await hauteur(page, "Backlog mis à jour"));
  // Dans un élément de la liste du jour : la liste reste bien formée (RGAA 9.3).
  expect(await listesMalFormees(page)).toEqual([]);
  // Quitté puis rouvert : tout est lu, plus de ligne.
  await ouvrir(page, "général");
  await ouvrir(page, "équipe-produit");
  await expect(page.getByRole("main", { name: "#équipe-produit" })).toBeVisible();
  await expect(page.getByRole("main").getByText("Backlog mis à jour")).toBeVisible();
  await expect(ligne(page)).toHaveCount(0);
});

test("salon lu : pas de ligne", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await expect(page.getByRole("main").getByText("tu nous fais le point")).toBeVisible();
  await expect(ligne(page)).toHaveCount(0);
});

test.describe("fenêtre basse", () => {
  test.use({ viewport: { width: 1280, height: 440 } });

  test("les nouveaux messages dépassent l'écran : le salon s'ouvre sur la ligne", async ({ page, depart }) => {
    await ouvrirDemo(page, depart);
    await ouvrir(page, "équipe-produit");
    await expect(ligne(page)).toBeVisible();
    const zone = page.locator("main .scroller");
    const haut = await zone.evaluate((z) => z.getBoundingClientRect().top);
    const y = (await ligne(page).boundingBox())?.y ?? 0;
    expect(y).toBeGreaterThanOrEqual(haut);
    expect(y).toBeLessThan(haut + 60);
    // Pas tout en bas : la fin des nouveaux messages est plus bas.
    expect(await zone.evaluate((z) => Math.abs(z.scrollTop))).toBeGreaterThan(0);
  });
});

/** Le message qui contient `texte`, dans le canal ouvert. */
const message = (page: Page, texte: string) =>
  page.getByRole("main").locator(".msg[data-id]").filter({ hasText: texte }).first();

/** La ligne est juste au-dessus du message : sous le précédent, au-dessus de lui. */
async function ligneAuDessus(page: Page, texte: string) {
  await expect(ligne(page)).toBeVisible();
  const y = (await ligne(page).boundingBox())?.y ?? 0;
  expect(y).toBeLessThan(await hauteur(page, texte));
}

test("« Marquer comme non lu » sur un message : la ligne au-dessus de lui, puis une visite le rend lu (#741)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  const texte = "tu nous fais le point";
  await expect(page.getByRole("main").getByText(texte)).toBeVisible();
  await expect(ligne(page)).toHaveCount(0);
  await message(page, texte).hover();
  await message(page, texte).getByRole("button", { name: "Plus d’actions" }).click();
  await page.getByRole("menu", { name: "Actions du message" }).getByRole("menuitem", { name: "Marquer comme non lu" }).click();
  // Tout de suite : la ligne au-dessus du message, et le canal non lu dans la liste.
  await ligneAuDessus(page, texte);
  await expect(canaux(page).getByRole("button", { name: /^général,.*non lu/ })).toBeVisible();

  // Quitté : il reste non lu, à sa place dans la liste. Un accusé de lecture prévu avant la
  // marque le relisait à ce moment-là, et la rangée sautait sous le clic suivant (#827).
  await ouvrir(page, "équipe-produit");
  await expect(canaux(page).getByRole("button", { name: /^général,.*non lu/ })).toBeVisible();
  // Rouvert : la ligne au même endroit, et le canal redevient lu.
  await ouvrir(page, "général");
  await ligneAuDessus(page, texte);
  await expect(canaux(page).getByRole("button", { name: /^général(,|$)/ })).not.toHaveAccessibleName(/non lu/);

  // Une visite de plus : plus de ligne.
  await ouvrir(page, "équipe-produit");
  await ouvrir(page, "général");
  await expect(page.getByRole("main").getByText(texte)).toBeVisible();
  await expect(ligne(page)).toHaveCount(0);
});

test("⌥ clic sur un message le marque comme non lu, comme dans Mattermost (#741)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const texte = "tu nous fais le point";
  await expect(page.getByRole("main").getByText(texte)).toBeVisible();
  await message(page, texte).click({ modifiers: ["Alt"], position: { x: 4, y: 4 } });
  await ligneAuDessus(page, texte);
  await expect(canaux(page).getByRole("button", { name: /^général,.*non lu/ })).toBeVisible();
});
