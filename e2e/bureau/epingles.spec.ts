// Messages épinglés d'un canal (#780), comme dans Mattermost : leur nombre dans l'en-tête et
// « Messages épinglés » dans le menu du canal ouvrent leur liste, du plus récent au plus ancien.
// Un clic mène au message ; qui peut épingler peut aussi les retirer.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

async function ouvrirMigration(page: Page) {
  await page.getByRole("navigation", { name: "Canaux" }).getByRole("button", { name: /^migration-tchap(,|$)/ }).click();
  await expect(page.getByRole("heading", { level: 1, name: /migration-tchap/ })).toBeVisible();
}

test("le nombre d'épinglés ouvre leur liste, la plus récente d'abord ; un clic mène au message", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await ouvrirMigration(page);
  const bouton = page.getByRole("button", { name: "Messages épinglés : 2 messages épinglés" });
  await expect(bouton).toHaveAttribute("aria-pressed", "false");
  await bouton.click();
  await expect(bouton).toHaveAttribute("aria-pressed", "true");
  const panneau = page.getByRole("complementary", { name: "Messages épinglés" });
  const liste = panneau.getByRole("listitem");
  await expect(liste).toHaveCount(2);
  // Avec ou sans lien de visio : tous y sont, le plus récent en haut.
  await expect(liste.nth(0)).toContainText("Le plan détaillé est dans Docs");
  await expect(liste.nth(1)).toContainText("Réunion Visio du canal");
  await liste.nth(1).getByRole("button").first().click();
  await expect(page.getByRole("main").getByRole("link", { name: "Réunion Visio du canal" })).toBeInViewport();
  // Un second clic sur le nombre referme le panneau.
  await bouton.click();
  await expect(panneau).toHaveCount(0);
});

test("« Messages épinglés » dans le menu du canal ; retirer un épinglé", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await ouvrirMigration(page);
  await page.getByTitle("Gérer le canal").click();
  await page.getByRole("menuitem", { name: "Messages épinglés" }).click();
  const panneau = page.getByRole("complementary", { name: "Messages épinglés" });
  await expect(panneau.getByRole("listitem")).toHaveCount(2);
  await panneau.getByRole("button", { name: /^Retirer des épinglés le message de / }).first().click();
  await expect(panneau.getByRole("listitem")).toHaveCount(1);
  // Le focus passe à l'entrée restante, pas à la page (RGAA 12.8).
  await expect(panneau.getByRole("listitem").first().getByRole("button").first()).toBeFocused();
  await expect(page.getByRole("button", { name: "Messages épinglés : 1 message épinglé" })).toBeVisible();
});
