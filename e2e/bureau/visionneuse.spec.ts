// Image en grand (#781) : ← et →, ou deux boutons, passent aux images voisines du canal
// sans refermer la vue ; + − et 0, ou deux boutons, zooment ; l'auteur et la date s'affichent.
// Zoomée, l'image défile avec les quatre flèches (#882). Chaque cran de zoom annonce son
// niveau (#883). L'image tient en entier dans la scène, et le bandeau laisse leur place aux
// boutons de la fenêtre du Mac (#1738).
import type { Locator } from "@playwright/test";
import { joindreImages } from "../images";
import { expect, guetter, ouvrirDemo, test } from "../outils";

test("passer d'une image à l'autre et zoomer, sans refermer la vue", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const zone = page.getByRole("main");
  await joindreImages(zone, ["rouge.png", "bleu.png"]);
  await zone.getByRole("textbox", { name: /^Message dans / }).press("Enter");

  await zone.getByRole("button", { name: "Ouvrir bleu.png" }).click();
  const vue = page.getByRole("dialog", { name: "bleu.png" });
  await expect(vue).toBeVisible();
  await expect(vue).toContainText("Aujourd’hui à");
  await expect(vue).toContainText(/Image \d+ sur \d+/);
  const precedente = vue.getByRole("button", { name: "Image précédente" });
  await expect(precedente).toBeEnabled();

  // ← : l'image d'avant, dans la même vue.
  await page.keyboard.press("ArrowLeft");
  const rouge = page.getByRole("dialog", { name: "rouge.png" });
  await expect(rouge).toBeVisible();
  await expect(page.getByRole("status").filter({ hasText: /^rouge\.png, image \d+ sur \d+$/ })).toBeAttached();
  await rouge.getByRole("button", { name: "Image suivante" }).click();
  await expect(page.getByRole("dialog", { name: "bleu.png" })).toBeVisible();
  // La dernière : « Image suivante » disparaît, le focus passe à l'autre flèche (RGAA 12.8).
  await expect(vue.getByRole("button", { name: "Image suivante" })).toBeHidden();
  await expect(vue.getByRole("button", { name: "Image précédente" })).toBeFocused();

  // Zoom : un cran de 1,5, puis 0 rend l'image entière. Il se mesure sur l'image chargée.
  await expect
    .poll(() => vue.locator("img:not([hidden])").first().evaluate((image: HTMLImageElement) => image.naturalWidth))
    .toBeGreaterThan(0);
  await vue.getByRole("button", { name: "Zoomer", exact: true }).click();
  await expect(vue).toHaveAttribute("style", /--zoom: 1\.5;/);
  await page.keyboard.press("+");
  await expect(vue).toHaveAttribute("style", /--zoom: 2\.25;/);
  await page.keyboard.press("0");
  await expect(vue).toHaveAttribute("style", /--zoom: 1;/);

  await page.keyboard.press("Escape");
  await expect(vue).toHaveCount(0);
});

/** Le décalage de l'image zoomée, en pixels : --zoom-x et --zoom-y de la vue. */
async function decalage(vue: Locator) {
  return vue.evaluate((el: HTMLElement) => ({
    x: parseFloat(el.style.getPropertyValue("--zoom-x")),
    y: parseFloat(el.style.getPropertyValue("--zoom-y")),
  }));
}

test("zoomée, l'image se déplace avec les quatre flèches (#882)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const zone = page.getByRole("main");
  await joindreImages(zone, ["rouge.png", "bleu.png"]);
  await zone.getByRole("textbox", { name: /^Message dans / }).press("Enter");

  await zone.getByRole("button", { name: "Ouvrir bleu.png" }).click();
  const vue = page.getByRole("dialog", { name: "bleu.png" });
  await expect
    .poll(() => vue.locator("img:not([hidden])").first().evaluate((image: HTMLImageElement) => image.naturalWidth))
    .toBeGreaterThan(0);

  // Entière : ↑ et ↓ ne font rien, la vue reste sur la même image.
  await page.keyboard.press("ArrowDown");
  await expect(vue).toHaveAttribute("style", /--zoom: 1;/);
  expect(await decalage(vue)).toEqual({ x: 0, y: 0 });

  // Zoomée au clavier : → montre plus à droite, donc l'image part vers la gauche ; ↓ de même.
  await page.keyboard.press("+");
  await page.keyboard.press("+");
  await expect(vue).toHaveAttribute("style", /--zoom: 2\.25;/);
  const depuis = await decalage(vue);
  await page.keyboard.press("ArrowRight");
  await expect.poll(async () => (await decalage(vue)).x).toBeLessThan(depuis.x);
  await page.keyboard.press("ArrowDown");
  await expect.poll(async () => (await decalage(vue)).y).toBeLessThan(depuis.y);
  // ← et ↑ la ramènent d'où elle vient.
  await page.keyboard.press("ArrowLeft");
  await page.keyboard.press("ArrowUp");
  await expect.poll(() => decalage(vue)).toEqual(depuis);
  // Les flèches n'ont pas changé d'image, et les deux boutons restent là pour le faire.
  await expect(vue).toBeVisible();
  await expect(vue.getByRole("button", { name: "Image précédente" })).toBeEnabled();

  // « 0 » rend l'image entière et recentrée : ← passe de nouveau à l'image d'avant.
  await page.keyboard.press("0");
  await expect(vue).toHaveAttribute("style", /--zoom: 1;/);
  expect(await decalage(vue)).toEqual({ x: 0, y: 0 });
  await page.keyboard.press("ArrowLeft");
  await expect(page.getByRole("dialog", { name: "rouge.png" })).toBeVisible();
});

test("chaque cran de zoom annonce le niveau (#883)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const zone = page.getByRole("main");
  await joindreImages(zone, ["zoom.png"]);
  await zone.getByRole("textbox", { name: /^Message dans / }).press("Enter");

  await zone.getByRole("button", { name: "Ouvrir zoom.png" }).click();
  const vue = page.getByRole("dialog", { name: "zoom.png" });
  await expect(vue).toBeVisible();
  await expect
    .poll(() => vue.locator("img:not([hidden])").first().evaluate((image: HTMLImageElement) => image.naturalWidth))
    .toBeGreaterThan(0);

  // Les annonces passent dans la région vive de la page et s'effacent au bout de quelques
  // secondes : les noter dès maintenant, avant le geste (#1135).
  const annonces = await guetter(page.locator(".live-region"), ".sr-only");

  // Deux crans de 1,5 (ZOOM_STEP) : 150 %, puis 225 %.
  await page.keyboard.press("+");
  await page.keyboard.press("+");
  await expect.poll(async () => (await annonces()).slice(-2)).toEqual(["Zoom 150\u00a0%", "Zoom 225\u00a0%"]);

  // − rend à 150 %.
  await page.keyboard.press("-");
  await expect.poll(async () => (await annonces()).at(-1)).toBe("Zoom 150\u00a0%");

  // « 0 » rend l'image entière.
  await page.keyboard.press("0");
  await expect.poll(async () => (await annonces()).at(-1)).toBe("Taille d’origine");

  // Les boutons annoncent de même ; Dézoomer ramène lui aussi à la taille d'origine.
  await vue.getByRole("button", { name: "Zoomer", exact: true }).click();
  await expect.poll(async () => (await annonces()).at(-1)).toBe("Zoom 150\u00a0%");
  await vue.getByRole("button", { name: "Dézoomer", exact: true }).click();
  await expect.poll(async () => (await annonces()).at(-1)).toBe("Taille d’origine");

  await page.keyboard.press("Escape");
  await expect(vue).toHaveCount(0);
});

for (const [forme, nom, largeur, hauteur] of [
  ["haute", "haute.png", 1170, 2532],
  ["large", "large.png", 3200, 900],
] as const) {
  test(`une image plus ${forme} que la fenêtre se voit en entier (#1738)`, async ({ page, depart }) => {
    await ouvrirDemo(page, depart);
    const zone = page.getByRole("main");
    await joindreImages(zone, [nom], { largeur, hauteur });
    await zone.getByRole("textbox", { name: /^Message dans / }).press("Enter");
    await zone.getByRole("button", { name: `Ouvrir ${nom}` }).click();
    const vue = page.getByRole("dialog", { name: nom });
    // L'image entière a remplacé la vignette, de même taille dans la démo : mesurée avant, la
    // vignette pouvait disparaître sous la mesure.
    const image = vue.locator(".viewer-stage img");
    await expect(image).toHaveCount(1);
    await expect.poll(() => image.evaluate((i: HTMLImageElement) => i.naturalWidth)).toBe(largeur);

    const cadre = await image.boundingBox();
    const scene = await vue.locator(".viewer-stage").boundingBox();
    if (!cadre || !scene) throw new Error("image ou scène invisible");
    expect(cadre.x).toBeGreaterThanOrEqual(scene.x);
    expect(cadre.y).toBeGreaterThanOrEqual(scene.y);
    expect(cadre.x + cadre.width).toBeLessThanOrEqual(scene.x + scene.width);
    expect(cadre.y + cadre.height).toBeLessThanOrEqual(scene.y + scene.height);
    // Réduite, pas écrasée : elle garde ses proportions.
    expect(cadre.width / cadre.height).toBeCloseTo(largeur / hauteur, 1);
  });
}

test("Mac : le bandeau commence après les boutons de la fenêtre (#1738)", async ({ page, depart }) => {
  test.skip(!depart.includes("mac"), "Ailleurs que sur Mac, la fenêtre garde sa barre de titre.");
  await ouvrirDemo(page, depart);
  const zone = page.getByRole("main");
  await joindreImages(zone, ["bleu.png"]);
  await zone.getByRole("textbox", { name: /^Message dans / }).press("Enter");
  // La visionneuse couvre les boutons dessinés par `?mac` ; macOS, lui, pose les vrais dessus.
  const feux = await page.locator(".topbar-lights").boundingBox();
  await zone.getByRole("button", { name: "Ouvrir bleu.png" }).click();
  const bandeau = page.getByRole("dialog", { name: "bleu.png" }).locator(".viewer-bar");
  const avatar = await bandeau.locator("> *").first().boundingBox();
  const auteur = await bandeau.locator(".viewer-who").boundingBox();
  if (!feux || !avatar || !auteur) throw new Error("bandeau ou boutons invisibles");
  expect(avatar.x).toBeGreaterThanOrEqual(feux.x + feux.width);
  expect(auteur.x).toBeGreaterThanOrEqual(feux.x + feux.width);
  // À leur hauteur, à 2 px près.
  expect(Math.abs(avatar.y + avatar.height / 2 - (feux.y + feux.height / 2))).toBeLessThanOrEqual(2);
});
