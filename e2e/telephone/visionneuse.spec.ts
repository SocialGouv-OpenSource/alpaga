// Image en grand au doigt (#336), en mode démo, dans WebKit (iPhone) et Chromium
// (Android) : toucher deux fois ou pincer pour zoomer, faire glisser l'image zoomée,
// la glisser vers le bas pour la fermer, ou la fermer par le retour du système ; la glisser
// de côté pour passer à une image voisine du canal (#2045).
//
// Playwright n'a pas de toucher à plusieurs doigts dans WebKit : les gestes passent par
// des événements de pointeur envoyés à la scène, comme ceux du doigt. Un dernier essai,
// dans Chromium seul, pose de vrais doigts : le navigateur ne doit pas prendre le geste.
import type { Locator, Page } from "@playwright/test";
import { joindreImages } from "../images";
import { expect, ouvrirDemo, test } from "../outils";

type Point = { x: number; y: number };
type Cadre = { x: number; y: number; width: number; height: number };

const visionneuse = (page: Page) => page.getByRole("dialog", { name: "plan-de-bascule.png" });
const vignette = (page: Page) => page.getByRole("button", { name: "Ouvrir plan-de-bascule.png" });

/** Ouvre en grand l'image du plan de bascule, dans #support-utilisateurs. */
async function ouvrirImage(page: Page, depart: string): Promise<Locator> {
  await ouvrirDemo(page, depart);
  await page
    .getByRole("region", { name: "Canaux" })
    .getByRole("button", { name: /^support-utilisateurs(,|$)/ })
    .tap();
  await vignette(page).tap();
  const dialog = visionneuse(page);
  await expect(dialog).toBeVisible();
  // L'image entière a remplacé la vignette : une seule image dans la scène.
  await expect(dialog.locator(".viewer-stage img")).toHaveCount(1);
  return dialog;
}

/** Le cadre de l'image à l'écran, zoom compris. */
async function cadre(dialog: Locator): Promise<Cadre> {
  const box = await dialog.locator(".viewer-stage img:not([hidden])").boundingBox();
  if (!box) throw new Error("image invisible");
  return box;
}

/** Le cadre de la scène, où l'image zoomée reste. */
async function scene(dialog: Locator): Promise<Cadre> {
  const box = await dialog.locator(".viewer-stage").boundingBox();
  if (!box) throw new Error("scène invisible");
  return box;
}

/** Fraction de l'image (de 0 à 1 sur chaque axe) sous un point de l'écran. */
const sous = (c: Cadre, p: Point): Point => ({ x: (p.x - c.x) / c.width, y: (p.y - c.y) / c.height });

/** Doigts posés sur la scène : événements de pointeur `touch`, l'un après l'autre. */
function doigts(dialog: Locator) {
  const cible = dialog.locator(".viewer-stage");
  /** Le premier doigt posé est le doigt « primaire ». */
  const envoyer = (type: string, id: number, p: Point, primaire = id === 1) =>
    cible.dispatchEvent(type, {
      pointerId: id,
      pointerType: "touch",
      isPrimary: primaire,
      button: 0,
      clientX: p.x,
      clientY: p.y,
      bubbles: true,
      cancelable: true,
    });
  return {
    envoyer,
    /** Les deux touchers partent d'un bloc dans la page : leur délai ne dépend pas de la charge de la machine. */
    async toucherDeuxFois(p: Point) {
      await cible.evaluate((scene, { x, y }) => {
        for (const type of ["pointerdown", "pointerup", "pointerdown", "pointerup"])
          scene.dispatchEvent(
            new PointerEvent(type, { pointerId: 1, pointerType: "touch", isPrimary: true, button: 0, clientX: x, clientY: y, bubbles: true, cancelable: true }),
          );
      }, p);
    },
    /** Deux doigts à l'horizontale autour de `centre`, écartés de `de` à `a` pixels. */
    async pincer(centre: Point, de: number, a: number) {
      const doigt = (id: number, ecart: number): Point => ({ x: centre.x + (id === 1 ? -ecart : ecart) / 2, y: centre.y });
      await envoyer("pointerdown", 1, doigt(1, de));
      await envoyer("pointerdown", 2, doigt(2, de));
      for (let i = 1; i <= 5; i++) {
        const ecart = de + ((a - de) * i) / 5;
        await envoyer("pointermove", 1, doigt(1, ecart));
        await envoyer("pointermove", 2, doigt(2, ecart));
      }
      await envoyer("pointerup", 1, doigt(1, a));
      await envoyer("pointerup", 2, doigt(2, a));
    },
    /** Un doigt qui glisse de `de` à `a`. */
    async glisser(de: Point, a: Point, id = 1) {
      await envoyer("pointerdown", id, de, true);
      for (let i = 1; i <= 5; i++)
        await envoyer("pointermove", id, { x: de.x + ((a.x - de.x) * i) / 5, y: de.y + ((a.y - de.y) * i) / 5 }, true);
      await envoyer("pointerup", id, a, true);
    },
  };
}

/** Un doigt (la souris de Playwright) qui glisse lentement vers le bas, puis s'arrête et se lève. */
async function glisserLentement(page: Page, de: Point, dy: number) {
  await page.mouse.move(de.x, de.y);
  await page.mouse.down();
  for (let i = 1; i <= 6; i++) {
    await page.mouse.move(de.x, de.y + (dy * i) / 6);
    await page.waitForTimeout(25);
  }
  // Arrêté avant de se lever : le geste n'a plus d'élan.
  await page.waitForTimeout(150);
  await page.mouse.up();
}

test("toucher deux fois zoome sur le point touché, puis revient à l'image entière", async ({ page, depart }) => {
  const dialog = await ouvrirImage(page, depart);
  const entiere = await cadre(dialog);
  // Vers la droite de l'image, sur « Jeudi ».
  const point = { x: entiere.x + entiere.width * 0.8, y: entiere.y + entiere.height * 0.45 };
  const avant = sous(entiere, point);

  await doigts(dialog).toucherDeuxFois(point);
  await expect.poll(async () => (await cadre(dialog)).width / entiere.width).toBeCloseTo(2.5, 2);
  // Le point touché n'a pas bougé : la même partie de l'image est sous le doigt.
  const zoomee = await cadre(dialog);
  expect(sous(zoomee, point).x).toBeCloseTo(avant.x, 2);
  expect(sous(zoomee, point).y).toBeCloseTo(avant.y, 2);

  await doigts(dialog).toucherDeuxFois(point);
  await expect.poll(async () => (await cadre(dialog)).width).toBeCloseTo(entiere.width, 0);
  expect((await cadre(dialog)).x).toBeCloseTo(entiere.x, 0);
  expect((await cadre(dialog)).y).toBeCloseTo(entiere.y, 0);
});

test("pincer zoome, au plus quatre fois ; le doigt déplace l'image zoomée sans laisser de vide", async ({ page, depart }) => {
  const dialog = await ouvrirImage(page, depart);
  const entiere = await cadre(dialog);
  const bord = await scene(dialog);
  const centre = { x: entiere.x + entiere.width / 2, y: entiere.y + entiere.height / 2 };
  const geste = doigts(dialog);

  // Doigts deux fois plus écartés : image deux fois plus grande, toujours centrée sous les doigts.
  await geste.pincer(centre, 80, 160);
  let c = await cadre(dialog);
  expect(c.width / entiere.width).toBeCloseTo(2, 2);
  expect(c.x + c.width / 2).toBeCloseTo(centre.x, 0);
  // Beaucoup plus : le zoom s'arrête à quatre fois.
  await geste.pincer(centre, 40, 400);
  c = await cadre(dialog);
  expect(c.width / entiere.width).toBeCloseTo(4, 2);

  // Tirée loin vers la droite, l'image s'arrête à son bord gauche : pas de vide à gauche.
  await geste.glisser(centre, { x: centre.x + 2000, y: centre.y });
  c = await cadre(dialog);
  expect(c.x).toBeCloseTo(bord.x, 0);
  // Tirée loin vers le bas : plus haute que la scène (l'écran de l'iPhone des essais), elle
  // la couvre encore ; moins haute (celui du Pixel), elle y reste entière.
  await geste.glisser(centre, { x: centre.x, y: centre.y + 2000 });
  c = await cadre(dialog);
  if (c.height > bord.height) expect(c.y).toBeCloseTo(bord.y, 0);
  else expect(c.y + c.height).toBeCloseTo(bord.y + bord.height, 0);
  // Zoomée, un glissement vers le bas la déplace : elle ne se ferme pas.
  await expect(dialog).toBeVisible();

  // Doigts rapprochés : retour à l'image entière, à sa place.
  await geste.pincer(centre, 400, 40);
  c = await cadre(dialog);
  expect(c.width).toBeCloseTo(entiere.width, 0);
  expect(c.x).toBeCloseTo(entiere.x, 0);
  expect(c.y).toBeCloseTo(entiere.y, 0);
});

test("glisser vers le bas ferme l'image ; un petit glissement la remet en place", async ({ page, depart }) => {
  const dialog = await ouvrirImage(page, depart);
  const entiere = await cadre(dialog);
  const centre = { x: entiere.x + entiere.width / 2, y: entiere.y + entiere.height / 2 };

  // Un petit glissement lent : l'image revient à sa place, la visionneuse reste ouverte.
  await glisserLentement(page, centre, 60);
  await expect.poll(async () => (await cadre(dialog)).y).toBeCloseTo(entiere.y, 0);
  await expect(dialog).toBeVisible();

  // Vers le côté, à zoom 1, rien ne bouge.
  await doigts(dialog).glisser(centre, { x: centre.x + 150, y: centre.y + 10 });
  expect((await cadre(dialog)).x).toBeCloseTo(entiere.x, 0);
  await expect(dialog).toBeVisible();

  // Assez loin vers le bas : la visionneuse se ferme, et le focus revient à la vignette.
  await glisserLentement(page, centre, 200);
  await expect(dialog).toBeHidden();
  await expect(vignette(page)).toBeFocused();
  // Le canal reste ouvert.
  await expect(page.getByRole("region", { name: "#support-utilisateurs", exact: true })).toBeVisible();
});

test("un doigt dont la fin n'est jamais arrivée ne fait pas pincer le suivant", async ({ page, depart }) => {
  const dialog = await ouvrirImage(page, depart);
  const entiere = await cadre(dialog);
  const centre = { x: entiere.x + entiere.width / 2, y: entiere.y + entiere.height / 2 };
  const geste = doigts(dialog);
  // Un geste repris par le système : la page peut ne jamais recevoir sa fin.
  await geste.envoyer("pointerdown", 11, centre, true);
  // Le doigt suivant, seul à l'écran, glisse vers le bas : la visionneuse se ferme.
  await geste.glisser(centre, { x: centre.x, y: centre.y + 200 }, 12);
  await expect(dialog).toBeHidden();
});

test("le retour du système ferme l'image, même zoomée, et seulement elle", async ({ page, depart }) => {
  const dialog = await ouvrirImage(page, depart);
  const entiere = await cadre(dialog);
  await doigts(dialog).toucherDeuxFois({ x: entiere.x + entiere.width / 2, y: entiere.y + entiere.height / 2 });
  await expect.poll(async () => (await cadre(dialog)).width / entiere.width).toBeCloseTo(2.5, 2);
  await page.goBack();
  await expect(dialog).toBeHidden();
  await expect(page.getByRole("region", { name: "#support-utilisateurs", exact: true })).toBeVisible();
  // Rouverte, l'image est de nouveau entière.
  await vignette(page).tap();
  await expect(visionneuse(page).locator(".viewer-stage img")).toHaveCount(1);
  expect((await cadre(visionneuse(page))).width).toBeCloseTo(entiere.width, 0);
});

test("au vrai doigt, le navigateur laisse les gestes à la visionneuse (Chromium, comme la WebView d'Android)", async ({ page, depart, browserName }) => {
  test.skip(browserName !== "chromium", "toucher à plusieurs doigts par le protocole de Chromium");
  const dialog = await ouvrirImage(page, depart);
  const cdp = await page.context().newCDPSession(page);
  const toucher = (type: "touchStart" | "touchMove" | "touchEnd", touchPoints: Point[]) =>
    cdp.send("Input.dispatchTouchEvent", { type, touchPoints: touchPoints.map((p, id) => ({ ...p, id })) });
  const entiere = await cadre(dialog);
  const centre = { x: entiere.x + entiere.width / 2, y: entiere.y + entiere.height / 2 };

  // Deux doigts qui s'écartent : l'image grandit, la page ne zoome pas.
  await toucher("touchStart", [{ x: centre.x - 40, y: centre.y }, { x: centre.x + 40, y: centre.y }]);
  for (let i = 1; i <= 6; i++)
    await toucher("touchMove", [{ x: centre.x - 40 - i * 10, y: centre.y }, { x: centre.x + 40 + i * 10, y: centre.y }]);
  await toucher("touchEnd", []);
  expect((await cadre(dialog)).width / entiere.width).toBeCloseTo(2.5, 1);
  expect(await page.evaluate(() => window.visualViewport?.scale ?? 1)).toBe(1);

  // Deux doigts qui se rapprochent : l'image entière.
  await toucher("touchStart", [{ x: centre.x - 100, y: centre.y }, { x: centre.x + 100, y: centre.y }]);
  for (let i = 1; i <= 6; i++)
    await toucher("touchMove", [{ x: centre.x - 100 + i * 15, y: centre.y }, { x: centre.x + 100 - i * 15, y: centre.y }]);
  await toucher("touchEnd", []);
  expect((await cadre(dialog)).width).toBeCloseTo(entiere.width, 0);

  // Un doigt qui glisse vers le bas : la visionneuse se ferme.
  await toucher("touchStart", [centre]);
  for (let i = 1; i <= 8; i++) await toucher("touchMove", [{ x: centre.x, y: centre.y + i * 25 }]);
  await toucher("touchEnd", []);
  await expect(dialog).toBeHidden();
});

test("Android : l'heure et les icônes des barres du système en clair tant que l'image est ouverte", async ({
  page,
  depart,
  browserName,
}) => {
  test.skip(browserName !== "chromium", "pont d'Android, simulé dans Chromium");
  // Le pont de MainActivity, simulé : il garde chaque réglage des barres du système.
  await page.addInitScript(() => {
    const barres: boolean[] = [];
    Object.assign(window, {
      barres,
      AlpagaAndroid: {
        insets: () => JSON.stringify({ top: 0, right: 0, bottom: 0, left: 0, ime: false }),
        systemBars: (sombre: boolean) => barres.push(sombre),
      },
    });
  });
  const dernierReglage = () =>
    page.evaluate(() => {
      const barres = (window as unknown as { barres: boolean[] }).barres;
      return barres[barres.length - 1];
    });
  const dialog = await ouvrirImage(page, depart);
  // Thème clair : icônes claires sur le noir de la visionneuse.
  await expect.poll(dernierReglage).toBe(true);
  await dialog.getByRole("button", { name: "Fermer" }).tap();
  await expect(dialog).toBeHidden();
  // Puis foncées, comme le thème.
  await expect.poll(dernierReglage).toBe(false);
});

test("une image plus haute que l'écran se voit en entier (#1738)", async ({ page, depart }) => {
  const dialog = await ouvrirImage(page, depart);
  const image = dialog.locator(".viewer-stage img:not([hidden])");
  // La démo n'a qu'une image large : une image haute prend sa place.
  await image.evaluate(async (img: HTMLImageElement) => {
    const toile = document.createElement("canvas");
    toile.width = 600;
    toile.height = 2400;
    toile.getContext("2d")?.fillRect(0, 0, 600, 2400);
    img.src = toile.toDataURL("image/png");
    await img.decode();
  });
  const c = await cadre(dialog);
  const s = await scene(dialog);
  expect(c.y).toBeGreaterThanOrEqual(s.y);
  expect(c.y + c.height).toBeLessThanOrEqual(s.y + s.height);
  expect(c.width / c.height).toBeCloseTo(600 / 2400, 1);
});

/** Trois images envoyées dans #général ; ouvre celle du milieu en grand. */
async function ouvrirVoisines(page: Page, depart: string) {
  await ouvrirDemo(page, depart);
  await page
    .getByRole("region", { name: "Canaux" })
    .getByRole("button", { name: /^général(,|$)/ })
    .tap();
  const canal = page.getByRole("region", { name: "#général", exact: true });
  await joindreImages(canal, ["un.png", "deux.png", "trois.png"]);
  await canal.getByRole("button", { name: "Envoyer", exact: true }).tap();
  await canal.getByRole("button", { name: "Ouvrir trois.png" }).waitFor();
  await canal.getByRole("button", { name: "Ouvrir deux.png" }).tap();
  const vue = (nom: string) => page.getByRole("dialog", { name: nom });
  await pose(vue("deux.png"));
  return vue;
}

/** L'image entière est chargée, seule dans la scène, et au milieu. */
async function pose(dialog: Locator): Promise<Cadre> {
  await expect(dialog.locator(".viewer-stage img")).toHaveCount(1);
  const s = await scene(dialog);
  await expect
    .poll(async () => {
      const c = await cadre(dialog);
      return Math.abs(c.x + c.width / 2 - (s.x + s.width / 2));
    })
    .toBeLessThan(1);
  return cadre(dialog);
}

test("glisser de côté passe à l'image voisine du canal (#2045)", async ({ page, depart }) => {
  const vue = await ouvrirVoisines(page, depart);
  const rang = (dialog: Locator) => dialog.locator(".viewer-foot");
  await expect(rang(vue("deux.png"))).toHaveText("Image 2 sur 3");
  const entiere = await cadre(vue("deux.png"));
  const centre = { x: entiere.x + entiere.width / 2, y: entiere.y + entiere.height / 2 };
  const vers = (dx: number): Point => ({ x: centre.x + dx, y: centre.y });

  // Vers la gauche : la suivante, annoncée, qui arrive à sa place.
  await doigts(vue("deux.png")).glisser(centre, vers(-200));
  await expect(vue("trois.png")).toBeVisible();
  await expect(rang(vue("trois.png"))).toHaveText("Image 3 sur 3");
  await expect(page.getByRole("status").filter({ hasText: "trois.png, image 3 sur 3" })).toBeAttached();
  await pose(vue("trois.png"));

  // La dernière : l'image résiste, puis revient.
  await doigts(vue("trois.png")).glisser(centre, vers(-200));
  await pose(vue("trois.png"));
  await expect(vue("trois.png")).toBeVisible();

  // Vers la droite : la précédente.
  await doigts(vue("trois.png")).glisser(centre, vers(200));
  await pose(vue("deux.png"));

  // Ramené avant d'être levé, le doigt annule.
  const geste = doigts(vue("deux.png"));
  await geste.envoyer("pointerdown", 1, centre);
  await geste.envoyer("pointermove", 1, vers(-200));
  expect((await cadre(vue("deux.png"))).x).toBeCloseTo(entiere.x - 200, 0);
  await geste.envoyer("pointermove", 1, vers(-10));
  await geste.envoyer("pointerup", 1, vers(-10));
  await pose(vue("deux.png"));

  // Vers le bas, l'image se ferme toujours.
  await geste.glisser(centre, { x: centre.x, y: centre.y + 200 });
  await expect(page.locator(".viewer")).toHaveCount(0);
});

test("zoomée, l'image se déplace sans laisser sa place ; la voisine s'ouvre entière (#2045)", async ({ page, depart }) => {
  const vue = await ouvrirVoisines(page, depart);
  const dialog = vue("deux.png");
  const entiere = await cadre(dialog);
  const centre = { x: entiere.x + entiere.width / 2, y: entiere.y + entiere.height / 2 };
  await doigts(dialog).pincer(centre, 80, 160);
  await doigts(dialog).glisser(centre, { x: centre.x - 250, y: centre.y });
  await expect(dialog).toBeVisible();
  expect((await cadre(dialog)).width / entiere.width).toBeCloseTo(2, 1);

  // Le bouton, lui, passe à la suivante, à sa taille.
  await dialog.getByRole("button", { name: "Image suivante" }).tap();
  expect((await pose(vue("trois.png"))).width).toBeCloseTo(entiere.width, 0);
});

test("les deux boutons sous l'image font comme le glissement (#2045)", async ({ page, depart }) => {
  const vue = await ouvrirVoisines(page, depart);
  const s = await scene(vue("deux.png"));
  for (const nom of ["Image précédente", "Image suivante"]) {
    const box = await vue("deux.png").getByRole("button", { name: nom }).boundingBox();
    expect(box?.width).toBeGreaterThanOrEqual(44);
    expect(box?.height).toBeGreaterThanOrEqual(44);
    // Ils ne couvrent pas l'image.
    expect(box?.y).toBeGreaterThanOrEqual(s.y + s.height);
  }
  await vue("deux.png").getByRole("button", { name: "Image suivante" }).tap();
  await expect(vue("trois.png")).toBeVisible();
  // Au bout, le bouton disparaît, et le focus va à l'autre (RGAA 12.8).
  await expect(vue("trois.png").getByRole("button", { name: "Image suivante" })).toBeHidden();
  await expect(vue("trois.png").getByRole("button", { name: "Image précédente" })).toBeFocused();
  await vue("trois.png").getByRole("button", { name: "Image précédente" }).tap();
  await expect(vue("deux.png")).toBeVisible();
});

test("sans animation si le téléphone demande moins de mouvement (#2045)", async ({ page, depart }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  const vue = await ouvrirVoisines(page, depart);
  const entiere = await cadre(vue("deux.png"));
  const centre = { x: entiere.x + entiere.width / 2, y: entiere.y + entiere.height / 2 };
  await doigts(vue("deux.png")).glisser(centre, { x: centre.x - 200, y: centre.y });
  await pose(vue("trois.png"));
  await expect(vue("trois.png")).not.toHaveClass(/viewer-settle/);
});
