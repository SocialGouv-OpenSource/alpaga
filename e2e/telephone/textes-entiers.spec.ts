// Noms longs lisibles en entier au doigt (#1485, RGAA 10.4) : un fichier avant et après l'envoi,
// puis dans la feuille du message ; les personnes qui ont réagi.
import { appuiLong, coupe, expect, ouvrirDemo, test } from "../outils";

const FICHIER = "compte-rendu-de-la-reunion-de-preparation-du-seminaire-de-direction-version-relue-et-corrigee.zip";

test("fichier : son nom entier avant et après l'envoi, et dans la feuille du message (#1485)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await page.getByRole("region", { name: "Canaux" }).getByRole("button", { name: /^général(,|$)/ }).first().tap();
  await page
    .locator('.m-channel input[type="file"]')
    .first()
    .setInputFiles({ name: FICHIER, mimeType: "application/zip", buffer: Buffer.alloc(300) });
  const joint = page.locator(".composer-file .attachment-name");
  await expect(joint).toHaveText(FICHIER);
  await expect.poll(() => coupe(joint), "joint à la saisie").toBe(false);
  await page.getByRole("button", { name: "Envoyer", exact: true }).tap();
  const carte = page.locator(".msg .attachment-name", { hasText: FICHIER });
  await expect(carte).toBeVisible();
  await expect.poll(() => coupe(carte), "carte du message").toBe(false);
  await page.locator(".msg", { hasText: FICHIER }).getByRole("button", { name: "Plus d’actions" }).focus();
  await page.keyboard.press("Enter");
  const apercu = page.locator(".m-sheet-preview", { hasText: FICHIER }).locator("span");
  await expect(apercu).toBeVisible();
  await expect.poll(() => coupe(apercu), "feuille du message").toBe(false);
});

test("réaction : le nom entier de chaque personne qui a réagi (#1485)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await page.getByRole("region", { name: "Canaux" }).getByRole("button", { name: /^migration-tchap(,|$)/ }).first().tap();
  await appuiLong(page, page.locator(".m-channel .reaction[data-reaction]").first());
  const nom = page.locator(".m-sheet-people .full-text").first();
  await expect(nom).toBeVisible();
  await page.mouse.up();
  await nom.evaluate((el) => (el.textContent = "Camille-Alexandrine de la Villardière-Saint-Christophe du Val d’Argenteuil"));
  await expect.poll(() => coupe(nom)).toBe(false);
});
