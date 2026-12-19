// Captures de référence du téléphone (#119) : les vues principales, en clair et en
// sombre, sur iPhone (WebKit) et Android (Chromium). Elles repèrent un changement de
// leur aspect. Réglages et mise à jour des références : `e2e/captures.ts`.
import { expect, test } from "../outils";
import { THEMES, attendreLaDemo, ouvrirPourCapture, reglerCaptures } from "../captures";

reglerCaptures();

for (const { theme, nom } of THEMES) {
  test(`liste des canaux, en ${nom}`, async ({ page, depart }) => {
    await ouvrirPourCapture(page, depart, theme);
    await expect(page.getByRole("region", { name: "Canaux" }).getByRole("heading", { level: 1 })).toBeVisible();
    await expect(page).toHaveScreenshot(`canaux-${nom}.png`);
  });

  test(`canal, en ${nom}`, async ({ page, depart }) => {
    await ouvrirPourCapture(page, depart, theme);
    await page.getByRole("button", { name: "général", exact: true }).tap();
    await attendreLaDemo(page);
    const canal = page.getByRole("region", { name: "#général", exact: true });
    await expect(canal.getByRole("textbox", { name: "Message dans #général" })).toBeVisible();
    await expect(page).toHaveScreenshot(`canal-${nom}.png`);
  });

  // Feuille « Notifications » d'un canal (#500) : niveaux sur une et deux lignes, état du téléphone.
  test(`feuille des notifications d'un canal, en ${nom}`, async ({ page, depart }) => {
    await ouvrirPourCapture(page, depart, theme);
    await page.getByRole("button", { name: "général", exact: true }).tap();
    await attendreLaDemo(page);
    await page
      .getByRole("region", { name: "#général", exact: true })
      .getByRole("button", { name: /^#général/ })
      .tap();
    await page
      .getByRole("dialog", { name: "Options du canal" })
      .getByRole("button", { name: /^Notifications/ })
      .tap();
    await attendreLaDemo(page);
    const feuille = page.getByRole("dialog", { name: "Notifications de #général", exact: true });
    await expect(feuille.getByRole("button", { name: /^Notifications de ce téléphone/ })).toContainText("Activées");
    await expect(page).toHaveScreenshot(`feuille-notifications-${nom}.png`);
  });
}

// Même feuille, « Ignorer les mentions @room » allumé, en sombre : le violet de la piste
// allumée ne tranche pas assez sur la feuille sombre, son liseré clair la détache (#500).
test("feuille des notifications d'un canal, @room ignoré, en sombre", async ({ page, depart }) => {
  await ouvrirPourCapture(page, depart, "dark");
  await page.getByRole("button", { name: "général", exact: true }).tap();
  await attendreLaDemo(page);
  await page
    .getByRole("region", { name: "#général", exact: true })
    .getByRole("button", { name: /^#général/ })
    .tap();
  await page
    .getByRole("dialog", { name: "Options du canal" })
    .getByRole("button", { name: /^Notifications/ })
    .tap();
  await attendreLaDemo(page);
  const feuille = page.getByRole("dialog", { name: "Notifications de #général", exact: true });
  await expect(feuille.getByRole("button", { name: /^Notifications de ce téléphone/ })).toContainText("Activées");
  await feuille.getByRole("switch").tap();
  // Le réglage est parti et enregistré : l'interrupteur ne reviendra pas en arrière.
  await attendreLaDemo(page);
  await expect(feuille.getByRole("switch")).toBeChecked();
  await expect(feuille.getByRole("status")).toContainText("mentions de tout le canal ignorées");
  await expect(page).toHaveScreenshot("feuille-notifications-room-ignore-sombre.png");
});
