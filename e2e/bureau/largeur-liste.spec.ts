// Largeur de la liste des canaux (#1677) : 264 px au départ ; une poignée sur son bord droit, à
// la souris et au clavier, de 224 px à ce qui laisse sa place à la conversation ; deux boutons
// dans « Apparence ». La poignée du panneau de droite a son essai dans `panneau.spec.ts`.
import type { Locator, Page } from "@playwright/test";
import { expect, focusAuClavier, ouvrirDemo, test } from "../outils";

const liste = (page: Page) => page.getByRole("navigation", { name: "Canaux" });
const poigneeDe = (page: Page) => liste(page).getByRole("separator", { name: "Largeur de la liste des canaux" });
const largeur = (zone: Locator) => zone.evaluate((e) => Math.round(e.getBoundingClientRect().width));

/** Fait glisser la poignée de `dx` pixels (vers la droite si positif). */
async function glisser(page: Page, dx: number) {
  const boite = await poigneeDe(page).boundingBox();
  if (!boite) throw new Error("poignée invisible");
  const x = boite.x + boite.width / 2;
  const y = boite.y + boite.height / 2;
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x + dx, y, { steps: 5 });
  await page.mouse.up();
}

async function ouvrirFil(page: Page) {
  await liste(page).getByRole("button", { name: /^équipe-produit(,|$)/ }).click();
  await page.getByRole("main").getByRole("button", { name: /^\d+ réponses?/ }).first().click();
  const fil = page.getByRole("complementary", { name: "Fil de discussion" });
  await expect(fil).toBeVisible();
  return fil;
}

test("à la souris : glisser la limite, dans les bornes ; un double clic rend 264 px", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  expect(await largeur(liste(page))).toBe(264);
  await glisser(page, 60);
  expect(await largeur(liste(page))).toBe(324);
  await expect(poigneeDe(page)).toHaveAttribute("aria-valuenow", "324");
  await glisser(page, -400);
  expect(await largeur(liste(page))).toBe(224);
  await glisser(page, 900);
  expect(await largeur(liste(page))).toBe(480);
  await poigneeDe(page).dblclick();
  expect(await largeur(liste(page))).toBe(264);
});

test("au clavier : → élargit et ← rétrécit, Début et Fin vont aux bornes ; la poignée se voit au focus", async ({
  page,
  depart,
  suivant,
  precedent,
}) => {
  await ouvrirDemo(page, depart);
  const poignee = poigneeDe(page);
  await expect(poignee).toHaveAttribute("aria-orientation", "vertical");
  await expect(poignee).toHaveAttribute("aria-valuetext", "264 pixels");
  await expect(poignee).toHaveAttribute("aria-valuemin", "224");
  await expect(poignee).toHaveAttribute("aria-controls", (await liste(page).getAttribute("id")) ?? "");
  const fond = () => poignee.evaluate((e) => getComputedStyle(e).backgroundColor);
  const avant = await fond();
  await focusAuClavier(page, poignee, suivant, precedent);
  expect(await fond()).not.toBe(avant);
  await page.keyboard.press("ArrowRight");
  await expect(poignee).toHaveAttribute("aria-valuenow", "280");
  expect(await largeur(liste(page))).toBe(280);
  await page.keyboard.press("Shift+ArrowRight");
  await expect(poignee).toHaveAttribute("aria-valuenow", "344");
  await page.keyboard.press("ArrowLeft");
  await expect(poignee).toHaveAttribute("aria-valuenow", "328");
  await page.keyboard.press("Home");
  await expect(poignee).toHaveAttribute("aria-valuenow", "224");
  await page.keyboard.press("End");
  await expect(poignee).toHaveAttribute("aria-valuenow", (await poignee.getAttribute("aria-valuemax")) ?? "");
});

test("panneau de droite ouvert : il cède sa place pendant le glissement, et le canal garde 400 px", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  const fil = await ouvrirFil(page);
  expect(await largeur(fil)).toBe(440);
  await glisser(page, 900);
  expect(await largeur(liste(page))).toBe(480);
  await expect.poll(() => largeur(fil)).toBe(336);
  expect(await largeur(page.getByRole("main"))).toBe(400);
  // La liste rétrécie, le panneau reprend la largeur qu'on lui avait donnée.
  await poigneeDe(page).dblclick();
  await expect.poll(() => largeur(fil)).toBe(440);
});

test("sans glisser : « Élargir » et « Rétrécir », dans « Apparence » (WCAG 2.5.7)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await page.getByRole("button", { name: "Mon compte", exact: true }).click();
  await page.getByRole("menuitem", { name: "Apparence", exact: true }).click();
  const reglage = page.getByRole("dialog", { name: "Apparence" }).getByRole("group", { name: "Largeur de la liste des canaux" });
  const elargir = reglage.getByRole("button", { name: "Élargir" });
  const retrecir = reglage.getByRole("button", { name: "Rétrécir" });
  await elargir.click();
  await expect(reglage.getByRole("status")).toHaveText("328 pixels");
  expect(await largeur(page.locator("#canaux"))).toBe(328);
  // Au clavier, jusqu'à la borne : le bouton devient inactif sans perdre le focus. Un clic ne le dirait
  // pas : sur Mac, WebKit ne donne pas le focus à un bouton cliqué.
  await retrecir.focus();
  for (let i = 0; i < 2; i++) await page.keyboard.press("Enter");
  await expect(reglage.getByRole("status")).toHaveText("224 pixels");
  await expect(retrecir).toHaveAttribute("aria-disabled", "true");
  // Un vrai `disabled` garderait le focus sous Chromium, sans plus rien recevoir du clavier.
  await expect(retrecir).toHaveJSProperty("disabled", false);
  await expect(retrecir).toBeFocused();
  await expect(elargir).not.toHaveAttribute("aria-disabled", /.*/);
});

test("la largeur est retenue, et ramenée dans les bornes quand la fenêtre rétrécit", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await glisser(page, 200);
  expect(await largeur(liste(page))).toBe(464);
  await page.reload();
  await expect(page.getByRole("log", { name: "Messages qui arrivent" })).toBeAttached();
  expect(await largeur(liste(page))).toBe(464);
  await page.setViewportSize({ width: 800, height: 720 });
  await expect.poll(() => largeur(liste(page))).toBe(336);
  expect(await largeur(page.getByRole("main"))).toBe(400);
  // Un clic sur la poignée, sans glisser, ne retient pas cette largeur réduite.
  await glisser(page, 0);
  expect(await largeur(liste(page))).toBe(336);
  // Au clavier non plus : déjà à la borne, → et Fin ne changent rien (#1805).
  await poigneeDe(page).focus();
  for (const touche of ["ArrowRight", "End"]) await page.keyboard.press(touche);
  await expect(poigneeDe(page)).toHaveAttribute("aria-valuenow", "336");
  await page.setViewportSize({ width: 1280, height: 720 });
  await expect.poll(() => largeur(liste(page))).toBe(464);
  // Fenêtre très étroite : le tiroir garde sa largeur, sans poignée.
  await page.setViewportSize({ width: 560, height: 720 });
  await page.getByRole("button", { name: "Liste des canaux" }).click();
  await expect.poll(() => largeur(liste(page))).toBe(264);
  await expect(page.locator(".side-resize")).toBeHidden();
  await page.setViewportSize({ width: 1280, height: 720 });
  await expect.poll(() => largeur(liste(page))).toBe(464);
});
