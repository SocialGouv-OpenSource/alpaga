// Enregistrer un message vocal (#964), en mode démo : le micro de la zone de saisie, réécouter,
// envoyer ou jeter. Le vrai micro est remplacé par un son de synthèse (un oscillateur), ou par
// un refus, comme celui du système ; l'accord du moteur (`capture.rs`) a ses propres essais.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const saisie = (page: Page) => page.getByRole("textbox", { name: /^Message dans / });
const enregistreur = (page: Page) => page.getByRole("group", { name: "Message vocal" });

type Micro = "son" | "refus" | "muet";

/**
 * Un micro de synthèse : `getUserMedia` rend le son d'un oscillateur (« son »), refuse
 * (« refus »), ou ne répond jamais (« muet »). Posé sur le prototype de `MediaDevices` : une
 * simple affectation sur `navigator.mediaDevices` n'est pas sûre partout, et le vrai micro du
 * navigateur répondrait à sa place.
 */
async function fauxMicro(page: Page, micro: Micro = "son") {
  await page.addInitScript((mode) => {
    if (typeof MediaDevices === "undefined") return;
    const getUserMedia = async () => {
      if (mode === "refus") throw new DOMException("refusé", "NotAllowedError");
      if (mode === "muet") return new Promise<MediaStream>(() => {});
      const context = new AudioContext();
      const oscillator = context.createOscillator();
      const destination = context.createMediaStreamDestination();
      oscillator.connect(destination);
      oscillator.start();
      return destination.stream;
    };
    Object.defineProperty(MediaDevices.prototype, "getUserMedia", { value: getUserMedia, configurable: true, writable: true });
  }, micro);
}

/**
 * Lance l'enregistrement, et rend « Arrêter ». Si le navigateur refuse d'enregistrer le son de
 * synthèse, l'enregistreur le dit (« Enregistrement impossible ») : l'essai échoue avec ce message.
 */
async function demarrer(page: Page) {
  await page.getByRole("button", { name: "Enregistrer un message vocal" }).click();
  const arreter = enregistreur(page).getByRole("button", { name: "Arrêter" });
  const refus = page.locator(".toast").filter({ hasText: /Enregistrement impossible|Micro refusé/ });
  await expect(arreter.or(refus)).toBeVisible();
  if (await refus.isVisible()) throw new Error((await refus.textContent()) ?? "");
  return arreter;
}

/** Sans MediaRecorder (WebKitGTK), le bouton n'est pas proposé : rien à essayer. */
async function sansEnregistreur(page: Page) {
  return page.evaluate(() => typeof MediaRecorder === "undefined");
}

test("enregistrer, arrêter, réécouter puis envoyer un message vocal (#964)", async ({ page, depart }) => {
  await fauxMicro(page);
  await ouvrirDemo(page, depart);
  test.skip(await sansEnregistreur(page), "pas de MediaRecorder dans ce navigateur");
  const arreter = await demarrer(page);
  await expect(arreter).toBeFocused();
  // On attend 0:02, pas 0:01 (#1630) : sous charge, le micro de synthèse part parfois avec
  // quelques dixièmes de retard, et un arrêt à 0:01 laissait un enregistrement de moins d'une
  // seconde, lu « 0:00 / 0:00 ». La durée attendue plus bas ne change pas.
  await expect(enregistreur(page)).toContainText(/Enregistrement 0:0[2-9]/);
  await arreter.click();

  const lecteur = enregistreur(page).getByRole("group", { name: "Réécouter le message vocal" });
  // La durée est connue, même pour le WebM de Chromium, qui ne la dit pas (#1484).
  await expect(lecteur).toContainText(/0:00 \/ 0:0[1-9]/);
  await expect(lecteur.getByRole("button", { name: "Lire" })).toBeVisible();
  const envoyer = enregistreur(page).getByRole("button", { name: "Envoyer" });
  await expect(envoyer).toBeFocused();
  // « Jeter » et « Envoyer » côte à côte, aussi dans la plus petite fenêtre.
  for (const largeur of [1280, 960]) {
    await page.setViewportSize({ width: largeur, height: 720 });
    const jeter = await enregistreur(page).getByRole("button", { name: "Jeter" }).boundingBox();
    expect((await envoyer.boundingBox())?.y).toBe(jeter?.y);
  }
  await envoyer.click();
  await expect(enregistreur(page)).toHaveCount(0);
  await expect(saisie(page)).toBeFocused();

  const dernier = page.getByRole("main").locator(".msg[data-id]").last();
  await expect(dernier).toContainText(/Message vocal\.(webm|ogg|m4a)/);
  // Le WebM de Chromium ne dit pas sa durée : il se lance quand même, et la durée s'affiche (#1484).
  await dernier.getByRole("button", { name: /^Écouter/ }).click();
  const recu = dernier.getByRole("group", { name: /^Son Message vocal/ });
  await expect(recu).toContainText(/ \/ 0:0[1-9]/);
  await expect.poll(() => recu.locator("audio").evaluate((el: HTMLAudioElement) => el.played.length)).toBeGreaterThan(0);
});

test("jeter un enregistrement : rien ne part, la saisie reprend le focus (#964)", async ({ page, depart }) => {
  await fauxMicro(page);
  await ouvrirDemo(page, depart);
  test.skip(await sansEnregistreur(page), "pas de MediaRecorder dans ce navigateur");
  const avant = await page.getByRole("main").locator(".msg[data-id]").count();
  await expect(await demarrer(page)).toBeFocused();
  await enregistreur(page).getByRole("button", { name: "Jeter" }).click();
  await expect(enregistreur(page)).toHaveCount(0);
  await expect(saisie(page)).toBeFocused();
  await expect(page.getByRole("main").locator(".msg[data-id]")).toHaveCount(avant);
});

test("micro refusé par le système : le dire, et rendre la zone de saisie (#964)", async ({ page, depart }) => {
  await fauxMicro(page, "refus");
  await ouvrirDemo(page, depart);
  test.skip(await sansEnregistreur(page), "pas de MediaRecorder dans ce navigateur");
  await page.getByRole("button", { name: "Enregistrer un message vocal" }).click();
  await expect(page.locator(".toast")).toContainText("Micro refusé");
  await expect(enregistreur(page)).toHaveCount(0);
  await expect(saisie(page)).toBeFocused();
});

test("un micro qui ne répond jamais : au bout de 5 s, le dire et rendre la zone de saisie, texte compris (#964)", async ({
  page,
  depart,
}) => {
  await fauxMicro(page, "muet");
  await ouvrirDemo(page, depart);
  test.skip(await sansEnregistreur(page), "pas de MediaRecorder dans ce navigateur");
  await saisie(page).fill("Un message commencé");
  await page.getByRole("button", { name: "Enregistrer un message vocal" }).click();
  await expect(enregistreur(page)).toContainText("Ouverture du micro");
  await expect(page.locator(".toast")).toContainText("Enregistrement impossible", { timeout: 10_000 });
  await expect(enregistreur(page)).toHaveCount(0);
  await expect(saisie(page)).toBeFocused();
  await expect(saisie(page)).toHaveValue("Un message commencé");
  await expect(page.getByRole("button", { name: "Enregistrer un message vocal" })).toBeEnabled();
});
