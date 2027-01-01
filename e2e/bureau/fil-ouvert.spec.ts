// Au bureau, le fil ouvert à droite reste quand on change de canal (#1841), comme dans Mattermost :
// on y répond sans quitter le canal affiché. Ce qui le ferme est essayé dans `store.fil-ouvert.test.ts`.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const canaux = (page: Page) => page.getByRole("navigation", { name: "Canaux" });
const canal = (page: Page, nom: string) => page.getByRole("main", { name: `#${nom}` });
const fil = (page: Page) => page.getByRole("complementary", { name: "Fil de discussion" });

async function ouvrir(page: Page, nom: string) {
  await canaux(page).getByRole("button", { name: new RegExp(`^${nom}(,|$)`) }).click();
  await expect(canal(page, nom)).toBeVisible();
}

async function ouvrirUnFil(page: Page) {
  await ouvrir(page, "incidents-prod");
  await canal(page, "incidents-prod").getByRole("button", { name: /^\d+ réponses?/ }).first().click();
  await expect(fil(page)).toContainText("dans #incidents-prod");
  const racine = await fil(page).locator(".msg[data-event-id]").first().getAttribute("data-event-id");
  expect(racine).toBeTruthy();
  return racine as string;
}

test("le fil reste à côté d'un autre canal ; on y répond, et « Voir dans le canal » ramène au sien", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const racine = await ouvrirUnFil(page);

  await ouvrir(page, "général");
  await expect(fil(page)).toContainText("dans #incidents-prod");
  await expect(fil(page).locator(`.msg[data-event-id="${racine}"]`)).toBeVisible();
  // Le focus suit le canal choisi, pas le panneau.
  await expect(fil(page).locator(":focus")).toHaveCount(0);

  const reponse = fil(page).getByRole("textbox", { name: "Répondre dans le fil" });
  await reponse.fill("Je regarde depuis un autre canal");
  await reponse.press("Enter");
  await expect(fil(page).locator(".msg").filter({ hasText: "Je regarde depuis un autre canal" })).toBeVisible();
  await expect(canal(page, "général")).toBeVisible();
  await expect(canal(page, "général").getByText("Je regarde depuis un autre canal")).toHaveCount(0);

  await fil(page).getByRole("button", { name: "Voir dans le canal" }).click();
  await expect(canal(page, "incidents-prod").locator(`.msg[data-event-id="${racine}"]`)).toBeFocused();
  await expect(fil(page).getByText("Je regarde depuis un autre canal")).toBeVisible();
});

test("dans une autre équipe, l'en-tête du fil dit aussi la sienne ; un autre panneau le remplace, Échap le ferme", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await ouvrirUnFil(page);
  const equipes = page.getByRole("navigation", { name: "Équipes" });
  await equipes.getByRole("button", { name: /^Direction du numérique/ }).click();
  await expect(fil(page)).not.toContainText("·");
  // N'importe quelle autre équipe : le canal affiché change, pas le fil.
  await equipes.getByRole("button", { name: /^Communauté/ }).click();
  await expect(fil(page)).toContainText("dans #incidents-prod · Direction du numérique");

  await page.getByRole("main").getByRole("button", { name: /^Membres/ }).click();
  await expect(fil(page)).toHaveCount(0);
  await expect(page.getByRole("complementary", { name: "Membres" })).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("complementary")).toHaveCount(0);
});

test.describe("fenêtre de 600 px (zoom à 200 %)", () => {
  test.use({ viewport: { width: 600, height: 600 } });
  test("le fil, qui cacherait le canal choisi, se ferme", async ({ page, depart }) => {
    await ouvrirDemo(page, depart);
    const tiroir = page.getByRole("button", { name: "Liste des canaux" });
    await tiroir.click();
    await ouvrirUnFil(page);
    await tiroir.click();
    await ouvrir(page, "général");
    await expect(fil(page)).toHaveCount(0);
  });
});
