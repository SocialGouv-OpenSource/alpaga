// Mise à jour de l'app de bureau (#10), côté page (#913) : la démo ouverte avec `?mise-a-jour`
// propose Alpaga 9.9.0. Le bandeau, « Plus tard », l'installation avec son avancement, l'échec
// de la première et « Réessayer », puis le bloc de « À propos d'Alpaga ». La recherche et
// l'installation réelles sont essayées dans `updates.rs`.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const avecMiseAJour = (depart: string) => `${depart}${depart.includes("?") ? "&" : "?"}mise-a-jour`;
const bandeau = (page: Page) => page.locator(".banner").filter({ hasText: "Alpaga 9.9.0" });

async function aPropos(page: Page) {
  await page.getByRole("button", { name: "Mon compte", exact: true }).click();
  await page.getByRole("menuitem", { name: "À propos d’Alpaga" }).click();
  return page.getByRole("dialog", { name: "À propos d’Alpaga" });
}

test("bandeau d'une nouvelle version : « Plus tard » le ferme, « À propos » la propose encore", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, avecMiseAJour(depart));
  // Le bandeau est dans une zone d'annonce : un lecteur d'écran l'entend sans y aller.
  const zone = page.getByRole("status").filter({ hasText: "Alpaga 9.9.0 est disponible." });
  await expect(zone).toBeVisible();
  await expect(bandeau(page).getByRole("button", { name: "Installer et redémarrer" })).toBeVisible();
  await bandeau(page).getByRole("button", { name: "Plus tard" }).click();
  await expect(bandeau(page)).toHaveCount(0);

  const fenetre = await aPropos(page);
  await expect(fenetre.getByRole("status")).toHaveText("Alpaga 9.9.0 est disponible.");
  await expect(fenetre.getByRole("button", { name: "Installer et redémarrer" })).toBeVisible();
});

test("installation : l'avancement, l'échec puis « Réessayer », jusqu'au redémarrage", async ({ page, depart }) => {
  await ouvrirDemo(page, avecMiseAJour(depart));
  await bandeau(page).getByRole("button", { name: "Installer et redémarrer" }).click();
  await expect(bandeau(page)).toContainText("Installation d’Alpaga 9.9.0");
  // Le pourcentage se voit, sans être annoncé à chaque pas.
  const pourcentage = bandeau(page).locator('[aria-hidden="true"]').filter({ hasText: /50\s%/ });
  await expect(pourcentage).toBeVisible();

  // La démo fait échouer la première installation.
  await expect(bandeau(page)).toContainText(/La mise à jour vers Alpaga 9\.9\.0 a échoué\s: le téléchargement a été interrompu\./);
  await bandeau(page).getByRole("button", { name: "Réessayer" }).click();
  await expect(bandeau(page)).toContainText(/100\s%/);
  await expect(bandeau(page)).toContainText("Alpaga redémarrera de lui-même.");
  await expect(bandeau(page).getByRole("button")).toHaveCount(0);

  // Pendant l'installation, « À propos » ne relance pas de recherche.
  const fenetre = await aPropos(page);
  await expect(fenetre.getByRole("status")).toContainText("Installation d’Alpaga 9.9.0…");
  await expect(fenetre.getByRole("button", { name: "Rechercher une mise à jour" })).toBeDisabled();
});

test("sans nouvelle version : pas de bandeau, et « À propos » dit qu'Alpaga est à jour", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const fenetre = await aPropos(page);
  await fenetre.getByRole("button", { name: "Rechercher une mise à jour" }).click();
  await expect(fenetre.getByRole("status")).toHaveText("Alpaga est à jour.");
  await expect(page.locator(".banner").filter({ hasText: "est disponible" })).toHaveCount(0);
});
