// Mots-clés de notification (#785), en mode démo : la liste du compte dans la fenêtre
// « Notifications », ajouter, retirer, et un mot refusé qui dit pourquoi. L'ajout et le retrait
// sont annoncés aux lecteurs d'écran (#885) ; le refus s'affiche, sans annonce de succès.
import type { Page } from "@playwright/test";
import { expect, guetter, ouvrirDemo, test } from "../outils";

async function ouvrir(page: Page) {
  await page.getByRole("button", { name: "Mon compte", exact: true }).click();
  await page.getByRole("menuitem", { name: "Notifications", exact: true }).click();
  return page.getByRole("dialog", { name: "Notifications" });
}

test("les mots-clés du compte se voient, s'ajoutent et se retirent (#785)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const fenetre = await ouvrir(page);
  const liste = fenetre.getByRole("list", { name: "Mots-clés suivis" });
  await expect(liste.getByRole("listitem")).toHaveText([/^astreinte/, /^séminaire/]);

  // Les annonces passent dans la région vive de la page et s'effacent au bout de quelques
  // secondes : les noter dès maintenant, avant le geste (#1135).
  const annonces = await guetter(page.locator(".live-region"), ".sr-only");

  const champ = fenetre.getByRole("textbox", { name: "Nouveau mot-clé" });
  await champ.fill("mise en production");
  await champ.press("Enter");
  await expect(liste.getByRole("listitem")).toHaveText([/^astreinte/, /^mise en production/, /^séminaire/]);
  await expect(champ).toHaveValue("");
  await expect(champ).toBeFocused();
  await expect.poll(async () => (await annonces()).at(-1)).toBe("Mot-clé «\u00a0mise en production\u00a0» ajouté.");

  await fenetre.getByRole("button", { name: "Retirer le mot-clé astreinte" }).click();
  await expect(liste.getByRole("listitem")).toHaveText([/^mise en production/, /^séminaire/]);
  await expect(champ).toBeFocused();
  await expect.poll(async () => (await annonces()).at(-1)).toBe("Mot-clé «\u00a0astreinte\u00a0» retiré.");

  // Refusé : la raison s'affiche, le mot reste dans le champ, et aucun succès n'est annoncé.
  await champ.fill("a/b");
  await champ.press("Enter");
  await expect(fenetre.getByRole("alert")).toHaveText("Un mot-clé ne contient pas de barre oblique.");
  await expect(champ).toHaveValue("a/b");
  await expect(liste.getByRole("listitem")).toHaveCount(2);
  expect((await annonces()).at(-1)).toBe("Mot-clé «\u00a0astreinte\u00a0» retiré.");
});
