// Lecteur des sons et des vidéos au téléphone (#1484) : cibles de 44 px, texte agrandi, et un curseur qui se
// glisse sans lancer la réponse au message.
import type { Page } from "@playwright/test";
import { VIDEO } from "../video-essai";
import { ciblesPetites, expect, immobile, joindre, ouvrirDemo, silence, test } from "../outils";

const SON = { nom: "note.wav", type: "audio/wav", base64: silence(60) };

async function ecouter(page: Page, depart: string, fichier = SON) {
  await ouvrirDemo(page, depart);
  await page.getByRole("button", { name: "général", exact: true }).tap();
  const canal = page.getByRole("region", { name: "#général" });
  await joindre(canal.locator('input[type="file"]'), [fichier]);
  await canal.getByRole("button", { name: "Envoyer", exact: true }).tap();
  await canal.getByRole("button", { name: new RegExp(`^(Écouter|Regarder) ${fichier.nom}`) }).tap();
  const lecteur = canal.getByRole("group", { name: new RegExp(`^(Son|Vidéo) ${fichier.nom}`) });
  await expect(lecteur).not.toContainText("/ 0:00");
  await immobile(page);
  return lecteur;
}

test("le lecteur se touche au doigt : 44 px, lire, arrêter, couper le son", async ({ page, depart }) => {
  await page.setViewportSize({ width: 360, height: 640 });
  const lecteur = await ecouter(page, depart);
  expect(await ciblesPetites(lecteur, 44)).toEqual([]);
  const curseur = (await lecteur.getByRole("slider").boundingBox())!;
  expect(curseur.height).toBeGreaterThanOrEqual(44);
  // Assez long pour viser au doigt, même sur un petit téléphone.
  expect(curseur.width).toBeGreaterThanOrEqual(140);
  await lecteur.getByRole("button", { name: "Pause" }).tap();
  await expect(lecteur.getByRole("button", { name: "Lire" })).toBeVisible();
  await lecteur.getByRole("button", { name: "Couper le son" }).tap();
  await expect(lecteur.locator("audio")).toHaveJSProperty("muted", true);
});

test("texte à 200 % sur 320 px : tout le lecteur tient dans sa carte", async ({ page, depart, browserName }) => {
  test.skip(browserName !== "chromium", "la police d'Android, simulée dans Chromium");
  await page.addInitScript(() => {
    Object.assign(window, {
      AlpagaAndroid: {
        insets: () => JSON.stringify({ top: 0, right: 0, bottom: 0, left: 0, ime: false }),
        systemBars: () => undefined,
        fontScale: () => 2,
      },
    });
  });
  await page.setViewportSize({ width: 320, height: 640 });
  const lecteur = await ecouter(page, depart);
  const sortis = await lecteur.evaluate((el) => {
    const cadre = el.getBoundingClientRect();
    return [...el.querySelectorAll("button, input, .media-time")]
      .filter((e) => {
        const r = e.getBoundingClientRect();
        return r.left < cadre.left || r.right > cadre.right || r.bottom > cadre.bottom || (e as HTMLElement).scrollWidth > r.width + 1;
      })
      .map((e) => e.getAttribute("aria-label") ?? e.textContent);
  });
  expect(sortis).toEqual([]);
  expect((await lecteur.getByRole("slider").boundingBox())!.width).toBeGreaterThanOrEqual(140);
});

test("glisser le curseur déplace la lecture, sans répondre au message", async ({ page, depart, browserName }) => {
  test.skip(browserName !== "chromium", "les gestes du doigt passent par le protocole de Chromium");
  const lecteur = await ecouter(page, depart);
  await lecteur.getByRole("button", { name: "Pause" }).tap();
  const boite = (await lecteur.getByRole("slider").boundingBox())!;
  const y = boite.y + boite.height / 2;
  const doigt = await page.context().newCDPSession(page);
  const toucher = (type: "touchStart" | "touchMove" | "touchEnd", x?: number) =>
    doigt.send("Input.dispatchTouchEvent", { type, touchPoints: x === undefined ? [] : [{ x, y }] });
  await toucher("touchStart", boite.x + 8);
  for (let i = 1; i <= 8; i++) await toucher("touchMove", boite.x + 8 + (i * (boite.width - 16)) / 8);
  await toucher("touchEnd");
  await expect.poll(() => lecteur.locator("audio").evaluate((el: HTMLAudioElement) => el.currentTime)).toBeGreaterThan(50);
  await expect(page.locator(".msg[data-swipe]")).toHaveCount(0);
  await expect(page.getByText("En réponse à")).toHaveCount(0);
});

test("une vidéo : lue sur place, 44 px, et le plein écran seulement là où il marche", async ({ page, depart, browserName }) => {
  const lecteur = await ecouter(page, depart, { nom: "visite.webm", type: "video/webm", base64: VIDEO });
  await expect(lecteur.locator("video")).toHaveAttribute("playsinline", "");
  expect(await ciblesPetites(lecteur, 44)).toEqual([]);
  // Android : la fenêtre de l'app referme aussitôt tout plein écran.
  await expect(lecteur.getByRole("button", { name: "Plein écran" })).toHaveCount(browserName === "chromium" ? 0 : 1);
});
