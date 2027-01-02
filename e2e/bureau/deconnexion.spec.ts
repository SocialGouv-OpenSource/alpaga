// Fermer la session (#945), en mode démo. Dans la démo, le menu du compte dit « Quitter la
// démo » là où l'app dit « Se déconnecter » : le même choix, qui rend l'écran de connexion
// (`commun/connexion.spec.ts`). Ici : ce que la page oublie alors du compte.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const canaux = (page: Page) => page.getByRole("navigation", { name: "Canaux" });
const fil = (page: Page) => page.getByRole("complementary", { name: "Fil de discussion" });

async function quitter(page: Page) {
  await page.getByRole("button", { name: "Mon compte", exact: true }).click();
  await page.getByRole("menuitem", { name: "Quitter la démo" }).click();
  await expect(page.getByRole("heading", { level: 1, name: "Connexion" })).toBeVisible();
}

test("à la fermeture de la session, la page oublie le compte : canaux, fil ouvert, section repliée (#945)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  const depuis = (await page.getByRole("heading", { level: 1 }).textContent()) ?? "";

  // Un autre canal, un fil ouvert, une section repliée.
  await canaux(page).getByRole("button", { name: "café", exact: true }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText(/café/);
  await page.getByRole("main").locator(".msg[data-id]").last().getByRole("button", { name: "Répondre dans le fil" }).focus();
  await page.keyboard.press("Enter");
  await expect(fil(page)).toBeVisible();
  const section = canaux(page).getByRole("button", { name: "Messages directs", exact: true });
  await section.click();
  await expect(section).toHaveAttribute("aria-expanded", "false");

  await quitter(page);
  // Plus rien du compte à l'écran : ni liste, ni conversation, ni panneau.
  await expect(canaux(page)).toHaveCount(0);
  await expect(fil(page)).toHaveCount(0);
  await expect(page.getByRole("log", { name: "Messages qui arrivent" })).toHaveCount(0);
  await expect(page).toHaveTitle("Connexion – Alpaga");

  // Une nouvelle session repart de zéro : le canal de départ, sans panneau, sections dépliées.
  await page.getByRole("button", { name: "Mode démo" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText(depuis);
  await expect(fil(page)).toHaveCount(0);
  await expect(canaux(page).getByRole("button", { name: "Messages directs", exact: true })).toHaveAttribute(
    "aria-expanded",
    "true",
  );
});

test("un message programmé serait perdu : la question mène à sa liste, ou ferme la session (#1912)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await page.getByRole("textbox", { name: /^Message dans/ }).fill("Le compte rendu est prêt.");
  await page.getByRole("button", { name: "Envoyer plus tard" }).click();
  await page.getByRole("dialog", { name: "Envoyer plus tard" }).getByRole("button", { name: "Demain à 9 h" }).click();

  const question = page.getByRole("alertdialog", { name: /^Quitter la démo/ });
  const demander = async () => {
    await page.getByRole("button", { name: "Mon compte", exact: true }).click();
    await page.getByRole("menuitem", { name: "Quitter la démo" }).click();
    await expect(question).toContainText("1 message programmé ne partira pas.");
  };
  await demander();
  await expect(question.getByRole("button", { name: "Annuler" })).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(question).toBeHidden();

  await demander();
  await question.getByRole("button", { name: "Voir le message" }).click();
  await expect(page.getByRole("complementary", { name: "Messages programmés" })).toContainText("Le compte rendu est prêt.");

  await demander();
  await question.getByRole("button", { name: "Quitter la démo" }).click();
  await expect(page.getByRole("heading", { level: 1, name: "Connexion" })).toBeVisible();
});
