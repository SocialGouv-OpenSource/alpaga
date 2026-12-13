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
}
