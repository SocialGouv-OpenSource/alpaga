// Canal remplacé par une nouvelle version (#1139), en mode démo. Avec `?canal-remplace`, le canal
// refonte-site l'est, et sa nouvelle version n'est pas encore rejointe.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const rangee = (page: Page) =>
  page.getByRole("navigation", { name: "Canaux" }).getByRole("button", { name: /^refonte-site/ });

test("l'ancien canal propose le nouveau, puis lui laisse sa place dans la liste (#1139)", async ({ page, depart }) => {
  await ouvrirDemo(page, `${depart}${depart.includes("?") ? "&" : "?"}canal-remplace`);
  await rangee(page).click();
  await expect(page.getByText("Ce canal a été remplacé par une nouvelle version.")).toBeVisible();

  await page.getByRole("button", { name: "Aller au nouveau canal" }).click();
  // Le nouveau canal est ouvert, sans bandeau, et l'ancien ne double plus son nom.
  await expect(page.getByText("Ce canal a été remplacé par une nouvelle version.")).toHaveCount(0);
  await expect(page.getByRole("heading", { level: 1 })).toContainText("refonte-site");
  await expect(rangee(page)).toHaveCount(1);
  await expect(rangee(page)).toHaveAttribute("aria-current", /.+/);
});
