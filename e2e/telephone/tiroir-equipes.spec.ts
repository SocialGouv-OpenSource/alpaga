// Tiroir des équipes au téléphone, en mode démo : il se ferme sans changer d'équipe (#1337). Un lecteur
// d'écran n'atteint ni le voile ni le glissement : il lui faut un bouton, dans la fenêtre.
import type { Page } from "@playwright/test";
import { expect, immobile, ouvrirDemo, test } from "../outils";

const ecran = (page: Page) => page.getByRole("region", { name: "Canaux" });
const tiroir = (page: Page) => page.getByRole("dialog", { name: "Équipes" });
const ouvrir = (page: Page) => ecran(page).getByRole("button", { name: /^Équipes/ });

test("« Fermer » referme le tiroir, garde l'équipe et rend le focus au bouton (#1337)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const titre = ecran(page).getByRole("heading", { level: 1 });
  const equipe = (await titre.textContent()) ?? "";
  expect(equipe).not.toBe("");
  await ouvrir(page).tap();
  // Le focus reste sur l'équipe affichée, pas sur la croix qui la précède.
  await expect(tiroir(page).locator('[aria-pressed="true"]')).toBeFocused();

  const fermer = tiroir(page).getByRole("button", { name: "Fermer", exact: true });
  // Une fois le tiroir arrivé : pendant qu'il glisse, WebKit arrondit 44 px à 43,99999 (#1712).
  await immobile(page);
  const boite = await fermer.boundingBox();
  expect(boite?.width).toBeGreaterThanOrEqual(44);
  expect(boite?.height).toBeGreaterThanOrEqual(44);
  await fermer.tap();
  await expect(tiroir(page)).toHaveCount(0);
  await expect(titre).toHaveText(equipe);
  await expect(ouvrir(page)).toBeFocused();
});
