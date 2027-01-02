// Tri au choix par section (#743), comme les catégories de Mattermost : par nom ou par
// activité récente, dans le menu « … » de la section. Gardé sur l'appareil.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const canaux = (page: Page) => page.getByRole("navigation", { name: "Canaux" });
const menu = (page: Page) => page.getByRole("menu", { name: "Section Canaux" });

test("le tri d'une section se choisit dans son menu, et reste après un rechargement (#743)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  const options = canaux(page).getByRole("button", { name: "Options de la section Canaux" });
  await options.click();
  await expect(menu(page).getByRole("menuitemradio", { name: "Par nom" })).toHaveAttribute("aria-checked", "true");
  await menu(page).getByRole("menuitemradio", { name: "Par activité récente" }).click();
  await expect(menu(page)).toBeHidden();
  await expect(page.locator(".live-region .sr-only")).toHaveText("Section « Canaux » triée par activité récente.");

  await page.reload();
  await expect(page.getByRole("log", { name: "Messages qui arrivent" })).toBeAttached();
  await options.click();
  await expect(menu(page).getByRole("menuitemradio", { name: "Par activité récente" })).toHaveAttribute(
    "aria-checked",
    "true",
  );
  // Une section intégrée n'a que le tri ; une section personnelle garde ses actions.
  await expect(menu(page).getByRole("menuitem")).toHaveCount(0);
});
