// « Envoyer plus tard » (#1776), en mode démo : programmer, retrouver, modifier, envoyer.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const canaux = (page: Page) => page.getByRole("navigation", { name: "Canaux" });
const saisie = (page: Page) => page.getByRole("textbox", { name: /^Message dans/ });
const fenetre = (page: Page) => page.getByRole("dialog", { name: "Envoyer plus tard" });
const panneau = (page: Page) => page.getByRole("complementary", { name: "Messages programmés" });

test("un message programmé attend dans sa liste ; on le modifie, puis on l'envoie (#1776)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const plusTard = page.getByRole("button", { name: "Envoyer plus tard" });
  const programmes = canaux(page).getByRole("button", { name: "Programmés" });
  // Rien d'écrit, rien de programmé : ni le bouton ni la liste.
  await expect(plusTard).toHaveCount(0);
  await expect(programmes).toHaveCount(0);

  await saisie(page).fill("Le compte rendu est prêt.");
  await plusTard.click();
  await expect(fenetre(page)).toContainText("Alpaga doit être ouvert et l’ordinateur allumé à l’heure choisie.");
  await fenetre(page).getByRole("button", { name: "Demain à 9 h" }).click();
  await expect(fenetre(page)).toBeHidden();
  await expect(saisie(page)).toHaveValue("");
  await expect(page.getByRole("main").getByText("Le compte rendu est prêt.")).toHaveCount(0);

  await programmes.click();
  await expect(panneau(page)).toContainText("Envoi demain à 09:00.");
  await panneau(page).getByRole("button", { name: "Modifier" }).click();
  await expect(saisie(page)).toHaveValue(/^Le compte rendu est prêt\.\s*$/);
  await expect(saisie(page)).toBeFocused();
  await expect(programmes).toHaveCount(0);

  // Une date passée ne se choisit pas ; une date à venir, si.
  await plusTard.click();
  const heure = fenetre(page).getByLabel("Une autre heure");
  await heure.fill("2020-01-01T09:00");
  await expect(fenetre(page).getByRole("button", { name: "Programmer" })).toBeDisabled();
  await heure.fill("2096-01-02T10:30");
  await fenetre(page).getByRole("button", { name: "Programmer" }).click();
  // Le panneau est resté ouvert.
  await panneau(page).getByRole("button", { name: "Envoyer maintenant" }).click();
  await expect(page.getByRole("main").locator(".msg[data-id]").last()).toContainText("Le compte rendu est prêt.");
  await expect(programmes).toHaveCount(0);
});
