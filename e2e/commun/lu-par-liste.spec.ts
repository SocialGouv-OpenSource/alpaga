// « Lu par » (#2010) : toutes les personnes dont la lecture s'arrête à un message, au bureau et au
// téléphone, en mode démo.
import type { Locator, Page } from "@playwright/test";
import { appuiLong, expect, ouvrirDemo, test } from "../outils";

const toucher = (cible: Locator, mobile: boolean) => (mobile ? cible.tap() : cible.click());
const fenetre = (page: Page) => page.getByRole("dialog", { name: "Lu par", exact: true });
const personnes = (page: Page) => fenetre(page).getByRole("listitem");

/** Par Échap au bureau ; au téléphone, par son bouton. */
async function fermer(page: Page, mobile: boolean) {
  if (mobile) await fenetre(page).getByRole("button", { name: "Fermer" }).tap();
  else await page.keyboard.press("Escape");
  await expect(fenetre(page)).toBeHidden();
}

/** Un message de #général que plusieurs personnes ont lu, et ses pastilles. */
async function ouvrirMessageLu(page: Page, depart: string, mobile: boolean) {
  await ouvrirDemo(page, depart);
  await toucher(page.getByRole("button", { name: /^général(,|$)/ }), mobile);
  const zone = page.getByRole(mobile ? "region" : "main", { name: "#général" });
  const ligne = zone.locator(".msg[data-id]").filter({ has: page.locator(".readers") }).last();
  const pastilles = ligne.getByRole("button", { name: /^Lu par / });
  await expect(pastilles).toBeVisible();
  return { ligne, pastilles };
}

test("les pastilles ouvrent la liste, et un nom sa fiche", async ({ page, depart, isMobile }) => {
  const { pastilles } = await ouvrirMessageLu(page, depart, isMobile);
  await toucher(pastilles, isMobile);
  await expect(fenetre(page)).toContainText("dont la lecture s’arrête à ce message");
  const n = await personnes(page).count();
  expect(n).toBeGreaterThan(3);
  await expect(personnes(page).locator("time[datetime]")).toHaveCount(n);

  const premiere = personnes(page).first().getByRole("button");
  const nom = await premiere.locator(".reader-name").innerText();
  await toucher(premiere, isMobile);
  await expect(fenetre(page).getByRole("heading", { name: nom })).toBeVisible();
  await expect(fenetre(page).getByRole("button", { name: "Envoyer un message" })).toBeVisible();
  // Tab reste dans la fenêtre.
  await page.keyboard.press("Tab");
  await page.keyboard.press("Tab");
  expect(await fenetre(page).evaluate((f) => f.contains(document.activeElement))).toBe(true);

  await toucher(fenetre(page).getByRole("button", { name: "Retour à la liste" }), isMobile);
  await expect(personnes(page)).toHaveCount(n);
  await expect(premiere).toBeFocused();
  await fermer(page, isMobile);
});

test("au clavier, les actions du message ouvrent la liste", async ({ page, depart, isMobile }) => {
  const { ligne } = await ouvrirMessageLu(page, depart, isMobile);
  await ligne.getByRole("button", { name: "Plus d’actions" }).focus();
  await page.keyboard.press("Enter");
  const actions = isMobile
    ? page.getByRole("dialog", { name: "Actions du message" })
    : page.getByRole("menu", { name: "Actions du message" });
  await actions.getByRole(isMobile ? "button" : "menuitem", { name: /^Lu par \d+ personnes$/ }).press("Enter");
  await expect(personnes(page).first()).toBeVisible();
  await fermer(page, isMobile);
  // Le focus revient au message, ou à son bouton.
  await expect.poll(() => ligne.evaluate((l) => l.contains(document.activeElement))).toBe(true);
});

test("téléphone : l'appui long sur les pastilles ouvre les actions du message, pas la liste", async ({ page, depart, isMobile }) => {
  test.skip(!isMobile, "au bureau, pas d'appui long");
  const { pastilles } = await ouvrirMessageLu(page, depart, isMobile);
  await appuiLong(page, pastilles);
  const actions = page.getByRole("dialog", { name: "Actions du message" });
  await expect(actions).toBeVisible();
  // Le doigt levé n'ouvre pas la liste en plus.
  await page.mouse.up();
  await actions.getByRole("button", { name: "Annuler" }).tap();
  await expect(actions).toBeHidden();
  await expect(fenetre(page)).toBeHidden();
});
