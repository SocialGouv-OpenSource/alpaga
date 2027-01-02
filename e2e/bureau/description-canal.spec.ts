// Description du canal, sous son nom (#2006) : ses adresses s'ouvrent dans le navigateur ;
// trop longue pour la ligne, elle se lit en entier sous l'en-tête, à la souris et au clavier.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

type Suivi = Window & { ouverts: string[] };

const LONGUE = [
  "Informations de la direction, comptes rendus de réunion et calendrier des instances.",
  "Comptes rendus : https://docs.exemple.fr/comptes-rendus.",
  "Questions : écrivez ici, une réponse arrive dans la journée, ou passez au bureau 214 le mardi matin.",
].join("\n");

const ligne = (page: Page) => page.locator("main header .head-topic");
const entiere = (page: Page) => page.getByRole("group", { name: "Description du canal" });

async function decrire(page: Page, texte: string) {
  await page.getByTitle("Gérer le canal").click();
  await page.getByRole("menuitem", { name: "Paramètres du canal" }).click();
  const fenetre = page.getByRole("dialog", { name: "Paramètres du canal" });
  await expect(fenetre.getByRole("textbox", { name: "Nom", exact: true })).not.toHaveValue("");
  await fenetre.getByRole("textbox", { name: /^Description/ }).fill(texte);
  await fenetre.getByRole("button", { name: "Enregistrer" }).click();
  await expect(fenetre).toBeHidden();
}

test.beforeEach(async ({ page, depart }) => {
  // Retient le lien ouvert (la démo l'ouvre par window.open), sans ouvrir d'onglet.
  await page.addInitScript(() => {
    const w = window as unknown as Suivi;
    w.ouverts = [];
    window.open = (url) => {
      w.ouverts.push(String(url));
      return null;
    };
  });
  await ouvrirDemo(page, depart);
});

const ouverts = (page: Page) => page.evaluate(() => (window as unknown as Suivi).ouverts);

test("une description courte ne change pas, et son adresse est un lien", async ({ page }) => {
  await expect(ligne(page)).toHaveText("Informations de la direction");
  await expect(ligne(page).getByRole("button")).toHaveCount(0);
  await decrire(page, "Agenda : https://agenda.exemple.fr/direction.");
  await expect(ligne(page).getByRole("button")).toHaveCount(0);
  // Le point final n'est pas dans l'adresse.
  await ligne(page).getByRole("link", { name: "https://agenda.exemple.fr/direction", exact: true }).click();
  expect(await ouverts(page)).toEqual(["https://agenda.exemple.fr/direction"]);
});

test("une description longue s'ouvre en entier, à la souris", async ({ page }) => {
  await decrire(page, LONGUE);
  const bouton = ligne(page).getByRole("button");
  await expect(bouton).toHaveAttribute("aria-expanded", "false");
  await bouton.click();
  await expect(bouton).toHaveAttribute("aria-expanded", "true");
  await expect(entiere(page)).toContainText("bureau 214 le mardi matin.");
  expect(await entiere(page).evaluate((el) => (el as HTMLElement).innerText.trim().split("\n").length)).toBe(3);
  await entiere(page).getByRole("link").click();
  expect(await ouverts(page)).toEqual(["https://docs.exemple.fr/comptes-rendus"]);
  await expect(entiere(page)).toBeVisible();
  // Le même bouton la referme, un clic ailleurs aussi.
  await bouton.click();
  await expect(entiere(page)).toBeHidden();
  await bouton.click();
  await expect(entiere(page)).toBeVisible();
  await page.getByRole("textbox", { name: /^Message dans / }).click();
  await expect(entiere(page)).toBeHidden();
  // Un autre canal ne la montre pas.
  await bouton.click();
  await expect(entiere(page)).toBeVisible();
  await page.getByRole("navigation", { name: "Canaux" }).getByRole("button", { name: /^annonces(,|$)/ }).click();
  await expect(ligne(page)).toHaveText("Annonces officielles");
  await expect(entiere(page)).toBeHidden();
});

test("au clavier : Entrée l'ouvre, Tab va au lien, Échap la referme et rend le focus", async ({ page, suivant }) => {
  await decrire(page, LONGUE);
  const bouton = ligne(page).getByRole("button");
  await bouton.focus();
  await page.keyboard.press("Enter");
  await expect(entiere(page)).toBeFocused();
  await page.keyboard.press(suivant);
  await expect(entiere(page).getByRole("link")).toBeFocused();
  await expect(page.locator(".link-status")).toHaveText("https://docs.exemple.fr/comptes-rendus");
  await page.keyboard.press("Escape");
  await expect(entiere(page)).toBeHidden();
  await expect(bouton).toBeFocused();
  // Sortir par Tab la referme aussi.
  await page.keyboard.press("Enter");
  await page.keyboard.press(suivant);
  await page.keyboard.press(suivant);
  await expect(entiere(page)).toBeHidden();
});

test("Maj+Tab revient au bouton ; Échap y referme la description, pas le fil ouvert à droite", async ({
  page,
  suivant,
  precedent,
}) => {
  await decrire(page, LONGUE);
  const message = page.getByRole("main").locator(".msg[data-id]").last();
  await message.hover();
  await message.getByRole("button", { name: "Répondre dans le fil" }).click();
  const fil = page.getByRole("complementary");
  await expect(fil).toBeVisible();
  const bouton = ligne(page).getByRole("button");
  await bouton.focus();
  await page.keyboard.press("Enter");
  await expect(entiere(page)).toBeFocused();
  await page.keyboard.press(suivant);
  await expect(entiere(page).getByRole("link")).toBeFocused();
  await page.keyboard.press(precedent);
  await expect(bouton).toBeFocused();
  await expect(entiere(page)).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(entiere(page)).toBeHidden();
  await expect(bouton).toBeFocused();
  await expect(fil).toBeVisible();
});

test("un nom cité, écrit de droite à gauche, ne déplace pas la phrase", async ({ page }) => {
  await decrire(page, "Voir https://matrix.to/#/@personne:exemple.fr pour toute question");
  await expect(ligne(page).locator("a.pill")).toHaveCSS("unicode-bidi", "isolate");
});

test("à 320 px, le menu du canal l'ouvre, sans rien couper", async ({ page }) => {
  await decrire(page, `${LONGUE}\nhttps://docs.exemple.fr/${"dossier-".repeat(12)}fin`);
  await page.setViewportSize({ width: 320, height: 640 });
  await expect(ligne(page)).toBeHidden();
  const menu = page.getByTitle("Gérer le canal");
  await menu.focus();
  await page.keyboard.press("Enter");
  await page.getByRole("menuitem", { name: "Lire la description" }).press("Enter");
  await expect(entiere(page)).toBeFocused();
  const [boite, deborde] = await Promise.all([
    entiere(page).boundingBox(),
    entiere(page).evaluate((el) => el.scrollWidth - el.clientWidth),
  ]);
  if (!boite) throw new Error("description invisible");
  expect(boite.x).toBeGreaterThanOrEqual(0);
  expect(boite.x + boite.width).toBeLessThanOrEqual(320);
  expect(deborde).toBe(0);
  await page.keyboard.press("Escape");
  await expect(entiere(page)).toBeHidden();
  await expect(menu).toBeFocused();
});
