// Transférer un message (#616), dans une vraie page (#938) : « Transférer… », dans « Plus
// d'actions », ouvre le choix du canal ou de la conversation ; le message y part tel quel,
// de sa propre part. En mode démo, où tous les canaux sont chiffrés : le refus d'un fichier
// chiffré vers un canal non chiffré n'y est pas jouable.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const canaux = (page: Page) => page.getByRole("navigation", { name: "Canaux" });
const lignes = (page: Page) => page.getByRole("main").locator(".msg[data-id]");
const message = (page: Page, texte: string) => lignes(page).filter({ hasText: texte }).first();
const actions = (page: Page) => page.getByRole("menu", { name: "Actions du message" });
const fenetre = (page: Page) => page.getByRole("dialog", { name: "Transférer le message" });
const recherche = (page: Page) => fenetre(page).getByRole("combobox", { name: "Transférer vers" });
const destinations = (page: Page) => fenetre(page).getByRole("listbox", { name: "Destinations" }).getByRole("option");
const confirmation = (page: Page) => page.locator(".toast").filter({ hasText: "Message transféré" });

async function demanderLeTransfert(page: Page, texte: string) {
  await message(page, texte).hover();
  await message(page, texte).getByRole("button", { name: "Plus d’actions" }).click();
  await actions(page).getByRole("menuitem", { name: "Transférer…" }).click();
  await expect(fenetre(page)).toBeVisible();
}

test("transférer le message d'un autre vers un canal : il y arrive de sa propre part (#938)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await demanderLeTransfert(page, "tu nous fais le point");
  // La fenêtre cite le message, et le focus est dans la recherche de la destination.
  await expect(fenetre(page).locator(".confirm-quote")).toContainText("Karim Benali");
  await expect(fenetre(page).locator(".confirm-quote")).toContainText("tu nous fais le point");
  await expect(recherche(page)).toBeFocused();

  // Quelques lettres, sans les accents : il ne reste que le canal cherché.
  await recherche(page).fill("cafe");
  await expect(destinations(page)).toHaveCount(1);
  await expect(destinations(page).first()).toContainText("café");
  await expect(destinations(page).first()).toHaveAttribute("aria-selected", "true");
  await page.keyboard.press("Enter");
  await expect(fenetre(page)).toBeHidden();
  await expect(confirmation(page)).toHaveText("Message transféré dans #café.");

  // Le message d'origine reste dans son canal.
  await expect(message(page, "tu nous fais le point")).toBeVisible();
  // Dans le canal de destination : le même texte, signé de soi et non de son auteur.
  await canaux(page).getByRole("button", { name: /^café(,|$)/ }).click();
  await expect(page.getByRole("heading", { level: 1, name: "#café" })).toBeVisible();
  const arrive = lignes(page).last();
  await expect(arrive).toContainText("tu nous fais le point sur la bascule Tchap au séminaire ?");
  await expect(arrive.locator(".msg-name")).not.toHaveText("Karim Benali");
  // C'est le sien : il se modifie et se supprime, ce qu'on ne peut pas faire du message d'un autre.
  await arrive.hover();
  await arrive.getByRole("button", { name: "Plus d’actions" }).click();
  await expect(actions(page).getByRole("menuitem", { name: "Modifier" })).toBeVisible();
  await expect(actions(page).getByRole("menuitem", { name: "Supprimer" })).toBeVisible();
});

test("transférer vers une conversation, choisie aux flèches ou d'un clic (#938)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await demanderLeTransfert(page, "tu nous fais le point");
  await recherche(page).fill("a");
  // Les flèches déplacent le choix, sans quitter la recherche.
  const choisie = fenetre(page).locator('[role="option"][aria-selected="true"]');
  await expect(choisie).toHaveCount(1);
  const premiere = await choisie.textContent();
  await page.keyboard.press("ArrowDown");
  await expect(choisie).not.toHaveText(premiere ?? "");
  await page.keyboard.press("ArrowUp");
  await expect(choisie).toHaveText(premiere ?? "");
  await expect(recherche(page)).toBeFocused();

  await recherche(page).fill("karim");
  await expect(destinations(page)).toHaveCount(1);
  await expect(destinations(page).first()).toContainText("Message direct");
  await destinations(page).first().click();
  await expect(fenetre(page)).toBeHidden();
  await expect(confirmation(page)).toHaveText("Message transféré à Karim Benali.");

  await canaux(page).getByRole("button", { name: /^Karim Benali(,|$)/ }).click();
  await expect(page.getByRole("heading", { level: 1, name: "Karim Benali" })).toBeVisible();
  await expect(lignes(page).last()).toContainText("tu nous fais le point sur la bascule Tchap au séminaire ?");
});

test("aucune destination trouvée, puis Échap : rien ne part (#938)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await demanderLeTransfert(page, "tu nous fais le point");
  await recherche(page).fill("zzzz");
  await expect(destinations(page)).toHaveCount(0);
  await expect(fenetre(page)).toContainText("Aucun canal ni conversation ne correspond.");
  // Entrée sans destination ne ferme rien et n'envoie rien.
  await page.keyboard.press("Enter");
  await expect(fenetre(page)).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(fenetre(page)).toBeHidden();
  await expect(confirmation(page)).toHaveCount(0);

  // La recherche abandonnée n'est pas gardée pour le transfert suivant.
  await demanderLeTransfert(page, "tu nous fais le point");
  await expect(recherche(page)).toHaveValue("");
  await fenetre(page).getByRole("button", { name: "Fermer" }).click();
  await expect(fenetre(page)).toBeHidden();
  await expect(confirmation(page)).toHaveCount(0);
});

test("un fichier d'un canal chiffré : la fenêtre dit où il peut aller, et il arrive en carte (#938)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await canaux(page).getByRole("button", { name: /^support-utilisateurs(,|$)/ }).click();
  await expect(page.getByRole("heading", { level: 1, name: "#support-utilisateurs" })).toBeVisible();
  await demanderLeTransfert(page, "export-canaux.csv");
  await expect(fenetre(page)).toContainText(
    "Ce fichier est chiffré : il ne peut aller que vers un canal ou une conversation chiffrés.",
  );
  await recherche(page).fill("café");
  await expect(destinations(page)).toHaveCount(1);
  // Un canal chiffré le reçoit : il n'est pas marqué « Non chiffré ».
  await expect(destinations(page).first()).not.toHaveAttribute("aria-disabled", "true");
  await destinations(page).first().click();
  await expect(confirmation(page)).toHaveText("Message transféré dans #café.");

  await canaux(page).getByRole("button", { name: /^café(,|$)/ }).click();
  await expect(page.getByRole("heading", { level: 1, name: "#café" })).toBeVisible();
  // Le fichier arrive en pièce jointe, avec son nom, et non en simple texte.
  await expect(lignes(page).last().locator(".attachment")).toContainText("export-canaux.csv");
});
