// Créer un sondage au téléphone (#701), en mode démo : le bouton de la barre « Outils de
// saisie » d'un canal, la fenêtre de création à 375 px, puis la carte du sondage. Pas de
// bouton dans un fil, comme au bureau (#637).
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

async function ouvrirGeneral(page: Page, depart: string) {
  await ouvrirDemo(page, depart);
  await page
    .getByRole("region", { name: "Canaux" })
    .getByRole("button", { name: /^général(,|$)/ })
    .tap();
  return page.getByRole("region", { name: "#général" });
}

test("créer un sondage depuis les outils de saisie d'un canal (#701)", async ({ page, depart }) => {
  const canal = await ouvrirGeneral(page, depart);
  await canal.getByRole("toolbar", { name: "Outils de saisie" }).getByRole("button", { name: "Créer un sondage" }).tap();

  const fenetre = page.getByRole("dialog", { name: "Créer un sondage" });
  await fenetre.getByRole("textbox", { name: "Question" }).fill("Quel jour pour la réunion ?");
  await fenetre.getByRole("textbox", { name: "Réponse 1" }).fill("Mardi");
  await fenetre.getByRole("textbox", { name: "Réponse 2" }).fill("Jeudi");

  // Ajouter puis retirer une réponse, au doigt : les champs restent dans l'écran.
  await fenetre.getByRole("button", { name: "Ajouter une réponse" }).tap();
  const troisieme = fenetre.getByRole("textbox", { name: "Réponse 3" });
  await expect(troisieme).toBeFocused();
  await expect(troisieme).toBeInViewport({ ratio: 1 });
  const retirer = fenetre.getByRole("button", { name: "Retirer la réponse 3" });
  await expect(retirer).toBeInViewport({ ratio: 1 });
  await retirer.tap();
  await expect(troisieme).toHaveCount(0);

  const creer = fenetre.getByRole("button", { name: "Créer le sondage" });
  await expect(creer).toBeInViewport({ ratio: 1 });
  await creer.tap();
  await expect(fenetre).toBeHidden();

  const sondage = canal.getByRole("group", { name: "Quel jour pour la réunion ?" });
  await expect(sondage).toBeVisible();
  await sondage.getByRole("radio", { name: "Jeudi" }).tap();
  await expect(sondage.getByRole("radio", { name: "Jeudi" })).toBeChecked();
});

test("pas de sondage dans un fil (#701)", async ({ page, depart }) => {
  const canal = await ouvrirGeneral(page, depart);
  const message = canal.locator(".msg[data-id]").filter({ hasText: "tu nous fais le point" }).first();
  await message.getByRole("button", { name: "Plus d’actions" }).focus();
  await page.keyboard.press("Enter");
  await page.getByRole("dialog", { name: "Actions du message" }).getByRole("button", { name: "Répondre dans le fil" }).tap();
  const fil = page.getByRole("complementary", { name: "Fil de discussion" });
  const outils = fil.getByRole("toolbar", { name: "Outils de saisie" });
  await expect(outils.getByRole("button", { name: "Insérer un emoji" })).toBeVisible();
  await expect(outils.getByRole("button", { name: "Créer un sondage" })).toHaveCount(0);
});
