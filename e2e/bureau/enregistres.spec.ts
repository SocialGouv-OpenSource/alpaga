// Messages enregistrés (#939), en mode démo : « Enregistrer », dans la barre d'actions d'un
// message, le range dans « Enregistrés », en haut de la liste des canaux. Le panneau les montre
// du plus récent au plus ancien, mène au message, et les retire ; le bouton du message aussi.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const message = (page: Page, texte: string) =>
  page.getByRole("main").locator(".msg[data-id]").filter({ hasText: texte }).first();
const panneau = (page: Page) => page.getByRole("complementary", { name: "Messages enregistrés" });
const VIDE = "Survolez un message et cliquez sur le signet pour le retrouver ici.";

async function ouvrirCanal(page: Page, nom: string) {
  await page
    .getByRole("navigation", { name: "Canaux" })
    .getByRole("button", { name: new RegExp(`^${nom}(,|$)`) })
    .click();
  await expect(page.getByRole("heading", { level: 1, name: new RegExp(nom) })).toBeVisible();
}

async function ouvrirEnregistres(page: Page) {
  await page.getByRole("navigation", { name: "Canaux" }).getByRole("button", { name: /^Enregistrés/ }).click();
  await expect(panneau(page)).toBeVisible();
}

async function enregistrer(page: Page, texte: string) {
  await message(page, texte).hover();
  await message(page, texte).getByRole("button", { name: "Enregistrer", exact: true }).click();
  await expect(message(page, texte).getByRole("button", { name: "Retirer des enregistrés" })).toBeVisible();
}

test("enregistrer un message, le retrouver dans « Enregistrés », puis l'en retirer", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await ouvrirEnregistres(page);
  await expect(panneau(page)).toContainText(VIDE);
  await expect(panneau(page).getByRole("listitem")).toHaveCount(0);

  const seminaire = message(page, "séminaire de direction");
  await seminaire.hover();
  const bouton = seminaire.getByRole("button", { name: "Enregistrer", exact: true });
  await expect(bouton).toBeVisible();
  await expect(seminaire.locator(".msg-flag")).toHaveCount(0);
  await bouton.click();

  // Le message le dit, son bouton change de nom, et le panneau ouvert le reçoit aussitôt.
  const retirer = seminaire.getByRole("button", { name: "Retirer des enregistrés" });
  await expect(retirer).toBeVisible();
  // Le nom dit seul l'état : « Retirer des enregistrés, activé » se contredirait (#1462).
  await expect(retirer).not.toHaveAttribute("aria-pressed");
  await expect(seminaire.locator(".msg-flag")).toHaveText("Enregistré");
  const entrees = panneau(page).getByRole("listitem");
  await expect(entrees).toHaveCount(1);
  await expect(entrees.first()).toContainText("#général · Direction du numérique");
  await expect(entrees.first()).toContainText("Nadia Haddad");
  await expect(entrees.first()).toContainText("séminaire de direction");
  await expect(panneau(page)).not.toContainText(VIDE);

  // Retiré depuis le panneau : le message du canal n'est plus marqué.
  await entrees.first().getByRole("button", { name: "Retirer des enregistrés" }).click();
  await expect(entrees).toHaveCount(0);
  await expect(panneau(page)).toContainText(VIDE);
  await expect(seminaire.locator(".msg-flag")).toHaveCount(0);
  await seminaire.hover();
  await expect(bouton).toBeVisible();
});

test("le plus récent en tête ; un clic mène au message, dans son canal ; le bouton du message le retire", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await enregistrer(page, "séminaire de direction");
  await ouvrirCanal(page, "café");
  await enregistrer(page, "Il reste des croissants");

  await ouvrirEnregistres(page);
  const entrees = panneau(page).getByRole("listitem");
  await expect(entrees).toHaveCount(2);
  await expect(entrees.nth(0)).toContainText("Il reste des croissants");
  await expect(entrees.nth(0)).toContainText("#café · Direction du numérique");
  await expect(entrees.nth(1)).toContainText("séminaire de direction");

  // Depuis un autre canal, l'entrée ramène à celui du message.
  await entrees.nth(1).getByRole("button").first().click();
  await expect(page.getByRole("heading", { level: 1, name: /général/ })).toBeVisible();
  await expect(message(page, "séminaire de direction")).toBeInViewport();
  // Le panneau reste ouvert, et le message y est toujours.
  await expect(entrees).toHaveCount(2);

  await message(page, "séminaire de direction").hover();
  await message(page, "séminaire de direction").getByRole("button", { name: "Retirer des enregistrés" }).click();
  await expect(entrees).toHaveCount(1);
  await expect(entrees.first()).toContainText("Il reste des croissants");
  await expect(message(page, "séminaire de direction").locator(".msg-flag")).toHaveCount(0);
});

test("une réponse de fil enregistrée : l'entrée dit « dans un fil », et rouvre le fil", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const racine = message(page, "séminaire de direction");
  await racine.getByRole("button", { name: "Répondre dans le fil" }).focus();
  await page.keyboard.press("Enter");
  const fil = page.getByRole("complementary", { name: "Fil de discussion" });
  await fil.getByRole("textbox", { name: "Répondre dans le fil" }).fill("Je m’inscris pour le séminaire.");
  await page.keyboard.press("Enter");
  const reponse = fil.locator(".msg[data-id]").filter({ hasText: "Je m’inscris pour le séminaire." });
  await reponse.hover();
  await reponse.getByRole("button", { name: "Enregistrer", exact: true }).click();
  await expect(reponse.locator(".msg-flag")).toHaveText("Enregistré");

  // « Enregistrés » prend la place du fil dans le panneau de droite.
  await ouvrirEnregistres(page);
  await expect(fil).toHaveCount(0);
  const entree = panneau(page).getByRole("listitem");
  await expect(entree).toHaveCount(1);
  await expect(entree).toContainText("#général · Direction du numérique · dans un fil");
  await entree.getByRole("button").first().click();
  await expect(fil).toBeVisible();
  await expect(reponse).toBeVisible();
  await expect(reponse.locator(".msg-flag")).toHaveText("Enregistré");
});
