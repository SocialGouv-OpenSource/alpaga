// Glisser un message vers la droite pour y répondre en le citant (#963), en mode démo. Playwright ne
// pose pas de vrai doigt dans WebKit : les gestes y passent par des événements de toucher. Dans
// Chromium, comme la WebView d'Android, de vrais doigts : le navigateur doit laisser le geste à la page,
// et garder le défilement.
import type { Locator, Page } from "@playwright/test";
import { appuiLong, expect, immobile, ouvrirDemo, test } from "../outils";

type Point = { x: number; y: number };

const canal = (page: Page) => page.getByRole("region", { name: "#migration-tchap", exact: true });
const message = (zone: Locator, texte: string) => zone.locator(".msg[data-id]").filter({ hasText: texte }).last();
const reponse = (zone: Locator) => zone.locator(".composer-context");

async function ouvrirCanal(page: Page, depart: string) {
  await ouvrirDemo(page, depart);
  await page.getByRole("region", { name: "Canaux" }).getByRole("button", { name: /^migration-tchap(,|$)/ }).tap();
  await expect(message(canal(page), "Le plan détaillé")).toBeVisible();
  await immobile(page);
}

/** Un doigt simulé sur `cible`, dont on choisit chaque place. */
function doigt(cible: Locator) {
  const envoyer = (type: string, p: Point, pose = true) => {
    const touches = pose ? [{ identifier: 1, clientX: p.x, clientY: p.y }] : [];
    return cible.dispatchEvent(type, { touches, targetTouches: touches, bubbles: true, cancelable: true });
  };
  return {
    poser: (p: Point) => envoyer("touchstart", p),
    aller: async (de: Point, a: Point, pas = 6) => {
      for (let i = 1; i <= pas; i++)
        await envoyer("touchmove", { x: de.x + ((a.x - de.x) * i) / pas, y: de.y + ((a.y - de.y) * i) / pas });
    },
    lever: (p: Point) => envoyer("touchend", p, false),
  };
}

async function glisser(cible: Locator, de: Point, dx: number, dy = 0) {
  const d = doigt(cible);
  const a = { x: de.x + dx, y: de.y + dy };
  await d.poser(de);
  await d.aller(de, a);
  await d.lever(a);
}

/** Le début du texte d'un message, loin des bords de l'écran. */
async function place(cible: Locator): Promise<Point> {
  const box = await cible.locator(".msg-body").boundingBox();
  if (!box) throw new Error("message invisible");
  return { x: box.x + 40, y: box.y + box.height / 2 };
}

const decalage = (cible: Locator) =>
  cible.evaluate((el) => Math.round(new DOMMatrix(getComputedStyle(el).transform).m41));

test("glissé assez loin, le message est cité dans la zone de saisie, qui prend le focus (#963)", async ({ page, depart }) => {
  await ouvrirCanal(page, depart);
  const zone = canal(page);
  const cible = message(zone, "Le plan détaillé");
  const de = await place(cible);
  const d = doigt(cible);
  await d.poser(de);
  await d.aller(de, { x: de.x + 40, y: de.y + 4 });
  // Il suit le doigt ; pas encore assez loin.
  await expect(cible).toHaveAttribute("data-swipe", "move");
  expect(await decalage(cible)).toBe(30);
  await d.aller({ x: de.x + 40, y: de.y + 4 }, { x: de.x + 90, y: de.y + 6 });
  await expect(cible).toHaveAttribute("data-swipe", "ready");
  await expect(reponse(zone)).toHaveCount(0);
  await d.lever({ x: de.x + 90, y: de.y + 6 });

  await expect(reponse(zone)).toContainText("En réponse à Sophie Martin");
  await expect(zone.getByRole("textbox", { name: /^Message dans / })).toBeFocused();
  // Le message est revenu à sa place.
  await expect(cible).not.toHaveAttribute("data-swipe");
  expect(await decalage(cible)).toBe(0);
});

test("trop court, ramené, vers la gauche, de biais ou depuis le bord : rien n'est cité (#963)", async ({
  page,
  depart,
  browserName,
}) => {
  await ouvrirCanal(page, depart);
  const zone = canal(page);
  const cible = message(zone, "Le plan détaillé");
  const de = await place(cible);

  await glisser(cible, de, 50);
  // Assez loin, puis ramené avant de lever le doigt : le geste s'annule.
  const d = doigt(cible);
  await d.poser(de);
  await d.aller(de, { x: de.x + 100, y: de.y });
  await expect(cible).toHaveAttribute("data-swipe", "ready");
  await d.aller({ x: de.x + 100, y: de.y }, { x: de.x + 20, y: de.y });
  await d.lever({ x: de.x + 20, y: de.y });
  await glisser(cible, { x: de.x + 120, y: de.y }, -110);
  await glisser(cible, de, 90, 80);
  await expect(cible).not.toHaveAttribute("data-swipe");
  await expect(reponse(zone)).toHaveCount(0);

  // Le bord gauche est au retour : le message ne suit pas le doigt, même assez loin.
  const bord = { x: 12, y: de.y };
  await d.poser(bord);
  await d.aller(bord, { x: bord.x + 150, y: bord.y });
  await expect(cible).not.toHaveAttribute("data-swipe");
  await d.lever({ x: bord.x + 150, y: bord.y });
  // Sur l'iPhone, ce geste ferme le canal (#1447) ; Android a le sien, hors de la page.
  if (browserName === "webkit") {
    await expect(zone).toHaveCount(0);
    await page.getByRole("region", { name: "Canaux" }).getByRole("button", { name: /^migration-tchap(,|$)/ }).tap();
    await expect(cible).toBeVisible();
    await immobile(page);
  }
  await expect(reponse(zone)).toHaveCount(0);

  // Un vrai glissement marche toujours ensuite.
  await glisser(cible, de, 100);
  await expect(reponse(zone)).toContainText("En réponse à Sophie Martin");
});

test("dans un fil, la réponse va dans la zone de saisie du fil (#963)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await page.getByRole("navigation", { name: "Sections" }).getByRole("button", { name: /^Fils/ }).tap();
  await page.getByRole("region", { name: "Fils de discussion" }).getByRole("button", { name: /^#équipe-produit/ }).first().tap();
  const fil = page.getByRole("complementary", { name: "Fil de discussion" });
  const cible = fil.locator(".msg[data-id]").last();
  await expect(cible).toBeVisible();
  await immobile(page);
  await glisser(cible, await place(cible), 100);
  await expect(reponse(fil)).toContainText("En réponse à");
  await expect(page.locator(".composer-context")).toHaveCount(1);
  await expect(fil.getByRole("textbox", { name: "Répondre dans le fil" })).toBeFocused();
});

test("l'appui long garde les actions, même si le doigt glisse ensuite (#963)", async ({ page, depart }) => {
  await ouvrirCanal(page, depart);
  const cible = message(canal(page), "Les prestataires gardent-ils");
  const de = await place(cible);
  await doigt(cible).poser(de);
  await appuiLong(page, cible.locator(".md"));
  await expect(page.getByRole("dialog", { name: "Actions du message" })).toBeVisible();
  await doigt(cible).aller(de, { x: de.x + 120, y: de.y });
  await expect(cible).not.toHaveAttribute("data-swipe");
  await doigt(cible).lever(de);
  await page.mouse.up();
  await expect(page.getByRole("dialog", { name: "Actions du message" })).toBeVisible();
  await expect(reponse(canal(page))).toHaveCount(0);
});

test("sans animation, le message ne bouge pas : le rond dit que la réponse est prête (#963)", async ({ page, depart }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await ouvrirCanal(page, depart);
  const cible = message(canal(page), "Le plan détaillé");
  const rond = () => cible.evaluate((el) => getComputedStyle(el, "::before").content);
  const de = await place(cible);
  const d = doigt(cible);
  await d.poser(de);
  await d.aller(de, { x: de.x + 40, y: de.y });
  expect(await rond()).toBe("none");
  await d.aller({ x: de.x + 40, y: de.y }, { x: de.x + 90, y: de.y });
  expect(await decalage(cible)).toBe(0);
  expect(await rond()).not.toBe("none");
  await d.lever({ x: de.x + 90, y: de.y });
  await expect(reponse(canal(page))).toBeVisible();
});

test("au vrai doigt, de côté la réponse, en hauteur le défilement (Chromium, comme la WebView d'Android) (#963)", async ({
  page,
  depart,
  browserName,
}) => {
  test.skip(browserName !== "chromium", "vrais doigts par le protocole de Chromium");
  await ouvrirCanal(page, depart);
  const zone = canal(page);
  const liste = zone.locator(".scroller");
  const haut = () => liste.evaluate((el) => Math.round(el.scrollTop));
  const cdp = await page.context().newCDPSession(page);
  const vraiDoigt = async (de: Point, dx: number, dy: number) => {
    const toucher = (type: "touchStart" | "touchMove" | "touchEnd", touchPoints: Point[]) =>
      cdp.send("Input.dispatchTouchEvent", { type, touchPoints });
    await toucher("touchStart", [de]);
    for (let i = 1; i <= 10; i++) await toucher("touchMove", [{ x: de.x + (dx * i) / 10, y: de.y + (dy * i) / 10 }]);
    await toucher("touchEnd", []);
  };

  // Parti du lien du message : la réponse est prête, et le lien ne s'ouvre pas.
  const cible = message(zone, "Le plan détaillé");
  const lien = await cible.getByRole("link", { name: "Plan de migration" }).boundingBox();
  if (!lien) throw new Error("lien invisible");
  const avant = await haut();
  await vraiDoigt({ x: Math.max(40, lien.x + 8), y: lien.y + lien.height / 2 }, 120, 6);
  await expect(reponse(zone)).toContainText("En réponse à Sophie Martin");
  expect(await haut()).toBe(avant);
  await expect(page.getByRole("dialog")).toHaveCount(0);

  await reponse(zone).getByRole("button", { name: "Annuler la réponse" }).tap();
  await expect(reponse(zone)).toHaveCount(0);
  // Vers le bas, un peu de biais : la liste défile, rien n'est cité.
  await immobile(page);
  await vraiDoigt(await place(cible), 30, 160);
  await expect.poll(haut).toBeLessThan(avant - 50);
  await expect(reponse(zone)).toHaveCount(0);
});
