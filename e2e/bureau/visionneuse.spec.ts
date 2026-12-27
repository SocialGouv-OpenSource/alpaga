// Image en grand (#781) : ← et →, ou deux boutons, passent aux images voisines du canal
// sans refermer la vue ; + − et 0, ou deux boutons, zooment ; l'auteur et la date s'affichent.
// Zoomée, l'image défile avec les quatre flèches (#882). Chaque cran de zoom annonce son
// niveau (#883).
import type { Locator } from "@playwright/test";
import { expect, guetter, ouvrirDemo, test } from "../outils";

/** Joint des images PNG faites à la volée, d'une couleur chacune, par le champ du trombone. */
async function joindreImages(zone: Locator, noms: string[]) {
  await zone.locator('input[type="file"]').evaluate(async (champ: HTMLInputElement, liste) => {
    const transfert = new DataTransfer();
    for (const [i, nom] of liste.entries()) {
      const toile = document.createElement("canvas");
      toile.width = 320;
      toile.height = 200;
      const dessin = toile.getContext("2d");
      if (!dessin) throw new Error("pas de toile");
      dessin.fillStyle = i ? "#3060c0" : "#c03030";
      dessin.fillRect(0, 0, 320, 200);
      const png = await new Promise<Blob>((ok) => toile.toBlob((b) => ok(b as Blob), "image/png"));
      transfert.items.add(new File([png], nom, { type: "image/png" }));
    }
    champ.files = transfert.files;
    champ.dispatchEvent(new Event("change", { bubbles: true }));
  }, noms);
  // Les fichiers n'entrent dans la zone de saisie qu'après leur lecture (`attachFiles`). Une
  // Entrée pressée avant ne trouve rien à envoyer, et l'essai attendait 30 s une image jamais
  // partie (#1034) : on attend donc de les y voir.
  for (const nom of noms) await expect(zone.getByRole("button", { name: `Retirer ${nom}` })).toBeVisible();
}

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
