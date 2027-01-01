// Noms longs lisibles en entier au doigt (#1485, RGAA 10.4) : un fichier avant et après l'envoi,
// puis dans la feuille du message ; les personnes qui ont réagi.
import { appuiLong, coupe, expect, immobile, joindre, ouvrirDemo, test } from "../outils";

const FICHIER = "compte-rendu-de-la-reunion-de-preparation-du-seminaire-de-direction-version-relue-et-corrigee.zip";

test("fichier : son nom entier avant et après l'envoi, et dans la feuille du message (#1485)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await page.getByRole("region", { name: "Canaux" }).getByRole("button", { name: /^général(,|$)/ }).first().tap();
  await joindre(page.locator('.m-channel input[type="file"]').first(), [{ nom: FICHIER, type: "application/zip" }]);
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

// À 200 %, le nom dépasse la zone des fichiers joints : il s'y fait défiler, du premier au dernier mot.
test("fichier joint, texte à 200 % : le nom se parcourt en entier, « Envoyer » reste visible (#1485)", async ({ page, depart }) => {
  await page.setViewportSize({ width: 375, height: 667 });
  await ouvrirDemo(page, depart);
  await page.getByRole("region", { name: "Canaux" }).getByRole("button", { name: /^général(,|$)/ }).first().tap();
  await joindre(page.locator('.m-channel input[type="file"]').first(), [{ nom: FICHIER, type: "application/zip" }]);
  const nom = page.locator(".composer-file .attachment-name");
  await expect(nom).toHaveText(FICHIER);
  await page.evaluate(() => (document.documentElement.dataset.textScale = "large"));
  await page.addStyleTag({ content: ".composer-file .attachment-text { font-size: 26px !important }" });
  await immobile(page);
  // Sans clavier, puis clavier ouvert : l'app ne garde que la hauteur visible (`--app-h`).
  for (const hauteur of [667, 400]) {
    // On pose --app-h et on mesure tout dans le même evaluate (#1632). Sinon l'app repose la
    // variable (MobileApp.tsx, sur un « resize » ou un relevé tardif à l'ouverture du clavier)
    // entre la pose et la mesure d'« Envoyer » faite à part : celle-ci retrouvait l'ancienne hauteur.
    const mesure = await page.locator(".composer-files").evaluate((zone, h) => {
      document.documentElement.style.setProperty("--app-h", `${h}px`);
      const texte = document.createRange();
      texte.selectNodeContents(zone.querySelector(".attachment-name")!);
      zone.scrollTop = 0;
      const haut = zone.getBoundingClientRect().top - texte.getBoundingClientRect().top;
      zone.scrollTop = zone.scrollHeight;
      const bas = texte.getBoundingClientRect().bottom - zone.getBoundingClientRect().bottom;
      const envoyer = document.querySelector('button[aria-label="Envoyer"]')!.getBoundingClientRect();
      return { haut: Math.max(0, Math.round(haut)), bas: Math.max(0, Math.round(bas)), basEnvoyer: envoyer.bottom };
    }, hauteur);
    expect({ haut: mesure.haut, bas: mesure.bas }, `hauteur ${hauteur}`).toEqual({ haut: 0, bas: 0 });
    expect(mesure.basEnvoyer, `« Envoyer », hauteur ${hauteur}`).toBeLessThanOrEqual(hauteur);
  }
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
