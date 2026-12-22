// « Mes fils » et « Tous les fils » (#988), en mode démo : le choix de la vue « Fils de
// discussion », ce qu'il montre, et sa tenue d'un chargement à l'autre. Retrouver un fil dans
// « Mes fils » après y avoir répondu a son essai dans `parcours.spec.ts`.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

async function ouvrirLesFils(page: Page) {
  await page.getByRole("navigation", { name: "Canaux" }).getByRole("button", { name: /^Fils de discussion/ }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Fils de discussion");
}
const choix = (page: Page, nom: string) =>
  page.getByRole("group", { name: "Fils affichés" }).getByRole("button", { name: nom, exact: true });
const fils = (page: Page) => page.getByRole("main").getByRole("listitem");

test("« Mes fils » au départ ; « Tous les fils » montre aussi les autres, et le choix est gardé (#988)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await ouvrirLesFils(page);
  await expect(choix(page, "Mes fils")).toHaveAttribute("aria-pressed", "true");
  await expect(choix(page, "Tous les fils")).toHaveAttribute("aria-pressed", "false");
  await expect(page.getByRole("main")).toContainText("Les fils où vous avez participé, dans tous vos canaux");
  // Les trois fils où vous avez écrit, ceux qui ont de nouvelles réponses en tête, le plus
  // récent d'abord. C'est la liste une fois « Mes fils » chargé : il arrive 700 ms après le
  // lancement, et avant lui #atlas-dev n'a pas encore ses nouvelles réponses. L'essai lisait
  // cette première liste, et ne passait que sur une machine rapide.
  await expect(fils(page)).toHaveText([
    /^#atlas-dev .*Nouvelles réponses/,
    /^#équipe-produit .*Nouvelles réponses/,
    /^#front-end /,
  ]);
  await expect(fils(page).nth(2)).not.toContainText("Nouvelles réponses");

  await choix(page, "Tous les fils").click();
  await expect(choix(page, "Tous les fils")).toHaveAttribute("aria-pressed", "true");
  await expect(choix(page, "Mes fils")).toHaveAttribute("aria-pressed", "false");
  await expect(page.getByRole("main")).toContainText("Les fils de toutes vos équipes");
  // Deux fils de plus, où vous n'avez rien écrit.
  await expect(fils(page)).toHaveCount(5);
  await expect(fils(page).filter({ hasText: /^#incidents-prod / })).toHaveCount(1);
  await expect(fils(page).filter({ hasText: /^#migration-tchap / })).toHaveCount(1);

  // Rechargée, la page garde « Tous les fils ».
  await page.reload();
  await ouvrirLesFils(page);
  await expect(choix(page, "Tous les fils")).toHaveAttribute("aria-pressed", "true");
  await expect(fils(page)).toHaveCount(5);

  await choix(page, "Mes fils").click();
  await expect(fils(page)).toHaveCount(3);
  await page.reload();
  await ouvrirLesFils(page);
  await expect(choix(page, "Mes fils")).toHaveAttribute("aria-pressed", "true");
});
