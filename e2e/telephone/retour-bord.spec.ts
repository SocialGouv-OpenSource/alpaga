// iPhone : revenir à l'écran du dessous en glissant depuis le bord gauche (#1447), en mode démo.
// Playwright ne pose pas de vrai doigt dans WebKit : des événements de toucher simulés. Que la
// WebView de l'app reçoive les touchers du bord se vérifie au simulateur (docs/recette.md).
import type { Locator, Page } from "@playwright/test";
import { expect, immobile, ouvrirDemo, test } from "../outils";

const canal = (page: Page) => page.getByRole("region", { name: "#migration-tchap", exact: true });
const fil = (page: Page) => page.getByRole("complementary", { name: "Fil de discussion" });
const liste = (page: Page) => page.getByRole("region", { name: "Canaux" });

async function ouvrirCanal(page: Page, depart: string) {
  await ouvrirDemo(page, depart);
  await liste(page).getByRole("button", { name: /^migration-tchap(,|$)/ }).tap();
  await expect(canal(page)).toBeVisible();
  await immobile(page);
}

async function ouvrirFil(page: Page) {
  await canal(page).getByRole("button", { name: /^4 réponses/ }).tap();
  await expect(fil(page)).toBeVisible();
  await immobile(page);
}

/** Un doigt simulé sur `cible`, qui passe par chaque abscisse de `places`, sans se lever. */
async function poser(cible: Locator, places: number[], dy = 0) {
  for (const [i, x] of places.entries()) {
    const touches = [{ identifier: 1, clientX: x, clientY: 400 + (dy * i) / places.length }];
    const type = i ? "touchmove" : "touchstart";
    await cible.dispatchEvent(type, { touches, targetTouches: touches, bubbles: true, cancelable: true });
  }
  // Le doigt s'arrête : sans élan, seule compte la distance.
  await cible.page().waitForTimeout(100);
}
const lever = (cible: Locator) =>
  cible.dispatchEvent("touchend", { touches: [], targetTouches: [], bubbles: true, cancelable: true });

test("depuis le bord gauche, le fil se ferme, puis le canal (#1447)", async ({ page, depart, browserName }) => {
  test.skip(browserName === "chromium", "Android a son propre geste de retour");
  await ouvrirCanal(page, depart);
  await ouvrirFil(page);
  const volet = page.locator(".m-rhs");
  await poser(volet, [4, 20, 60, 120, 180]);
  // L'écran suit le doigt.
  await expect(volet).toHaveAttribute("data-back", "ready");
  expect(await volet.evaluate((el) => new DOMMatrix(getComputedStyle(el).transform).m41)).toBe(176);
  // Le fil se ferme pendant le geste, et le focus revient aussitôt au canal : plus tard, iOS
  // n'ouvrirait plus le clavier au « glisser pour répondre » suivant.
  const focus = await volet.evaluate((el) => {
    el.dispatchEvent(new Event("touchend", { bubbles: true, cancelable: true }));
    return document.activeElement?.closest(".m-layer")?.className;
  });
  expect(focus).toBe("m-layer m-channel");
  // Son image finit de glisser, puis disparaît.
  await expect(volet).toHaveCount(0);
  await expect(fil(page)).toHaveCount(0);
  await expect(canal(page)).not.toHaveAttribute("inert");

  const ecran = page.locator(".m-channel");
  await poser(ecran, [4, 20, 60, 120, 180]);
  await lever(ecran);
  await expect(canal(page)).toHaveCount(0);
  await expect(page.locator(".m-page")).not.toHaveAttribute("inert");
  // L'historique a suivi : le canal se rouvre et se referme par la flèche.
  await liste(page).getByRole("button", { name: /^migration-tchap(,|$)/ }).tap();
  await canal(page).getByRole("button", { name: "Retour aux canaux" }).tap();
  await expect(canal(page)).toHaveCount(0);
});

test("ramené, trop court, en hauteur ou parti d'ailleurs : l'écran reste (#1447)", async ({ page, depart, browserName }) => {
  test.skip(browserName === "chromium", "Android a son propre geste de retour");
  await ouvrirCanal(page, depart);
  const ecran = page.locator(".m-channel");
  for (const [places, dy] of [
    [[4, 60, 200, 100, 30], 0],
    [[4, 20, 50, 80], 0],
    [[4, 20, 100, 200], 400],
    [[40, 80, 160, 260], 0],
  ] as const) {
    await poser(ecran, [...places], dy);
    await lever(ecran);
    await expect(ecran).not.toHaveAttribute("data-back");
  }
  await expect(canal(page)).toBeVisible();
  await expect(ecran.locator(".composer-context")).toHaveCount(0);
});

test("sans animation, l'écran ne bouge pas : un rond dit que lever le doigt suffit (#1447)", async ({
  page,
  depart,
  browserName,
}) => {
  test.skip(browserName === "chromium", "Android a son propre geste de retour");
  await page.emulateMedia({ reducedMotion: "reduce" });
  await ouvrirCanal(page, depart);
  const ecran = page.locator(".m-channel");
  const rond = () => ecran.evaluate((el) => getComputedStyle(el, "::before").content);
  await poser(ecran, [4, 20, 80]);
  expect(await rond()).toBe("none");
  await poser(ecran, [4, 20, 80, 200]);
  expect(await rond()).not.toBe("none");
  expect(await ecran.evaluate((el) => getComputedStyle(el).transform)).toBe("none");
  await lever(ecran);
  await expect(canal(page)).toHaveCount(0);
});

test("Android garde le retour du système : le bord ne fait rien dans la page (#1447)", async ({ page, depart, browserName }) => {
  test.skip(browserName !== "chromium", "l'app d'Android");
  await ouvrirCanal(page, depart);
  const ecran = page.locator(".m-channel");
  await poser(ecran, [4, 20, 60, 120, 180]);
  await expect(ecran).not.toHaveAttribute("data-back");
  await lever(ecran);
  await expect(canal(page)).toBeVisible();
});
