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

  // Une date passée ne se choisit pas, et la fenêtre dit pourquoi (#1985) ; une date à venir, si.
  await plusTard.click();
  const heure = fenetre(page).getByLabel("Une autre heure");
  await heure.fill("2020-01-01T09:00");
  await fenetre(page).getByRole("button", { name: "Programmer" }).click();
  await expect(fenetre(page).getByRole("alert")).toHaveText("Choisissez une heure à venir.");
  await expect(heure).toHaveAccessibleDescription("Choisissez une heure à venir.");
  await expect(heure).toHaveAttribute("aria-invalid", "true");
  await heure.fill("2096-01-02T10:30");
  await expect(fenetre(page).getByRole("alert")).toHaveCount(0);
  await expect(heure).not.toHaveAttribute("aria-invalid");
  await fenetre(page).getByRole("button", { name: "Programmer" }).click();
  // Le panneau est resté ouvert.
  await expect(panneau(page)).toContainText("Envoi le 2 janvier 2096 à 10:30.");
  await panneau(page).getByRole("button", { name: "Envoyer maintenant" }).click();
  await expect(page.getByRole("main").locator(".msg[data-id]").last()).toContainText("Le compte rendu est prêt.");
  await expect(programmes).toHaveCount(0);
});

test("supprimer puis envoyer au clavier : un second Entrée ne touche pas le message voisin (#1982)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  for (const texte of ["Premier point.", "Deuxième point.", "Troisième point."]) {
    await saisie(page).fill(texte);
    await page.getByRole("button", { name: "Envoyer plus tard" }).click();
    await fenetre(page).getByRole("button", { name: "Demain à 9 h" }).click();
    await expect(fenetre(page)).toBeHidden();
  }
  await canaux(page).getByRole("button", { name: "Programmés" }).click();
  const attente = panneau(page).getByRole("listitem");
  const premier = attente.filter({ hasText: "Premier point." });
  const deuxieme = attente.filter({ hasText: "Deuxième point." });
  const troisieme = attente.filter({ hasText: "Troisième point." });

  // Le focus va au message voisin, pas à son « Envoyer maintenant ».
  await premier.getByRole("button", { name: "Supprimer" }).press("Enter");
  await expect(premier).toHaveCount(0);
  await expect(deuxieme).toBeFocused();
  await page.keyboard.press("Enter");

  await deuxieme.getByRole("button", { name: "Envoyer maintenant" }).press("Enter");
  await expect(page.getByRole("main").locator(".msg[data-id]").last()).toContainText("Deuxième point.");
  await expect(troisieme).toBeFocused();
  await page.keyboard.press("Enter");

  // Le dernier laisse le focus au titre du panneau.
  await expect(attente).toHaveCount(1);
  await troisieme.getByRole("button", { name: "Supprimer" }).press("Enter");
  await expect(panneau(page).getByRole("heading", { name: "Messages programmés" })).toBeFocused();
  await expect(page.getByRole("main").locator(".msg[data-id]").last()).toContainText("Deuxième point.");
});
