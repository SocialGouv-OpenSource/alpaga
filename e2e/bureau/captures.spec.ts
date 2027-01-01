// Captures de référence du bureau (#119) : les vues principales, le canal en densité
// compacte (#793), le canal centré (#1007) et la fenêtre « Notifications de #canal »
// (#500), en clair et en sombre, dans Chromium (Windows) et WebKit (Mac) ; et l'image en
// grand (#1738), sur son fond noir dans les deux thèmes. Elles repèrent un changement de leur
// aspect.
// Réglages et mise à jour des références : `e2e/captures.ts`.
import { expect, test } from "../outils";
import { THEMES, attendreLaDemo, ouvrirPourCapture, reglerCaptures } from "../captures";
import { joindreImages } from "../images";

reglerCaptures();

for (const { theme, nom } of THEMES) {
  test(`canal, en ${nom}`, async ({ page, depart }) => {
    await ouvrirPourCapture(page, depart, theme);
    await expect(page.getByRole("heading", { level: 1, name: "#général" })).toBeVisible();
    await expect(page).toHaveScreenshot(`canal-${nom}.png`);
  });

  test(`canal en densité compacte, en ${nom}`, async ({ page, depart }) => {
    // Densité compacte (#793), réglée avant le chargement, comme après un rechargement.
    await page.addInitScript(() => localStorage.setItem("alpaga.densiteCompacte", "true"));
    await ouvrirPourCapture(page, depart, theme);
    await expect(page.getByRole("heading", { level: 1, name: "#général" })).toBeVisible();
    await expect(page.locator("main .msg.compact").first()).toBeVisible();
    await expect(page).toHaveScreenshot(`canal-compact-${nom}.png`);
  });

  test(`canal centré, en ${nom}`, async ({ page, depart }) => {
    // Conversation centrée (#1007), réglée avant le chargement.
    await page.addInitScript(() => localStorage.setItem("alpaga.conversationCentree", "true"));
    await ouvrirPourCapture(page, depart, theme);
    await expect(page.getByRole("heading", { level: 1, name: "#général" })).toBeVisible();
    await expect(page.getByRole("main")).toHaveClass(/\bcentered\b/);
    await expect(page).toHaveScreenshot(`canal-centre-${nom}.png`);
  });

  test(`fils de discussion, en ${nom}`, async ({ page, depart }) => {
    await ouvrirPourCapture(page, depart, theme);
    // Au clavier : la souris resterait sur la rangée, au survol.
    await page.getByRole("navigation", { name: "Canaux" }).getByRole("button", { name: /^Fils de discussion/ }).focus();
    await page.keyboard.press("Enter");
    await attendreLaDemo(page);
    await expect(page.getByRole("heading", { level: 1, name: "Fils de discussion" })).toBeVisible();
    // La liste du serveur est arrivée : la recherche est finie, avec le fil de la conversation
    // privée qu'elle apporte.
    const vue = page.getByRole("main");
    await expect(vue.getByRole("button", { name: /^Sophie Martin, Luc Petit · .*Nouvelles réponses/ })).toBeVisible();
    await expect(vue.getByText(/recherche en cours/)).toHaveCount(0);
    await expect(page).toHaveScreenshot(`fils-${nom}.png`);
  });

  test(`notifications du canal, en ${nom}`, async ({ page, depart }) => {
    await ouvrirPourCapture(page, depart, theme);
    // Au clavier : la souris resterait sur le menu, au survol.
    await page.getByRole("main").getByRole("button", { name: "#général", exact: true }).focus();
    await page.keyboard.press("Enter");
    await page.getByRole("menuitem", { name: "Préférences de notification…", exact: true }).focus();
    await page.keyboard.press("Enter");
    await attendreLaDemo(page);
    const fenetre = page.getByRole("dialog", { name: "Notifications de #général", exact: true });
    // La note dit l'état de l'ordinateur : ses réglages sont arrivés.
    await expect(fenetre.getByText(/^Sur cet ordinateur/)).toBeVisible();
    await expect(page).toHaveScreenshot(`notifications-canal-${nom}.png`);
  });
}

// Une image plus haute que la fenêtre, comme une capture de téléphone : son cadre blanc se voit
// des quatre côtés, et sur Mac le bandeau commence après les boutons de la fenêtre.
test("image en grand", async ({ page, depart }) => {
  await ouvrirPourCapture(page, depart, "light");
  const zone = page.getByRole("main");
  await joindreImages(zone, ["capture-telephone.png"], { largeur: 1170, hauteur: 2532 });
  await zone.getByRole("textbox", { name: "Message dans #général" }).press("Enter");
  await attendreLaDemo(page);
  const vignette = zone.getByRole("button", { name: "Ouvrir capture-telephone.png" });
  await vignette.focus();
  await page.keyboard.press("Enter");
  await attendreLaDemo(page);
  const image = page.getByRole("dialog", { name: "capture-telephone.png" }).locator("img:not([hidden])[alt]").last();
  await expect.poll(() => image.evaluate((i: HTMLImageElement) => i.naturalWidth)).toBe(1170);
  await expect(page).toHaveScreenshot("image-en-grand.png");
});
