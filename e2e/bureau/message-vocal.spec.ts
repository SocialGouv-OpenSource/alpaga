// Enregistrer un message vocal (#964), en mode démo : le micro de la zone de saisie, réécouter,
// envoyer ou jeter. Le vrai micro est remplacé par un son de synthèse (un oscillateur), ou par
// un refus, comme celui du système ; l'accord du moteur (`capture.rs`) a ses propres essais.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const saisie = (page: Page) => page.getByRole("textbox", { name: /^Message dans / });
const enregistreur = (page: Page) => page.getByRole("group", { name: "Message vocal" });

/** Un micro de synthèse : `getUserMedia` rend le son d'un oscillateur, ou refuse. */
async function fauxMicro(page: Page, refus = false) {
  await page.addInitScript((refuse) => {
    if (!navigator.mediaDevices) return;
    navigator.mediaDevices.getUserMedia = async () => {
      if (refuse) throw new DOMException("refusé", "NotAllowedError");
      const context = new AudioContext();
      const oscillator = context.createOscillator();
      const destination = context.createMediaStreamDestination();
      oscillator.connect(destination);
      oscillator.start();
      return destination.stream;
    };
  }, refus);
}

/** Sans MediaRecorder (WebKitGTK), le bouton n'est pas proposé : rien à essayer. */
async function sansEnregistreur(page: Page) {
  return page.evaluate(() => typeof MediaRecorder === "undefined");
}

test("enregistrer, arrêter, réécouter puis envoyer un message vocal (#964)", async ({ page, depart }) => {
  await fauxMicro(page);
  await ouvrirDemo(page, depart);
  test.skip(await sansEnregistreur(page), "pas de MediaRecorder dans ce navigateur");
  await page.getByRole("button", { name: "Enregistrer un message vocal" }).click();

  const arreter = enregistreur(page).getByRole("button", { name: "Arrêter" });
  await expect(arreter).toBeFocused();
  await expect(enregistreur(page)).toContainText(/Enregistrement 0:0[1-9]/);
  await arreter.click();

  await expect(enregistreur(page).locator("audio")).toHaveAccessibleName("Réécouter le message vocal");
  const envoyer = enregistreur(page).getByRole("button", { name: "Envoyer" });
  await expect(envoyer).toBeFocused();
  await envoyer.click();
  await expect(enregistreur(page)).toHaveCount(0);
  await expect(saisie(page)).toBeFocused();

  const dernier = page.getByRole("main").locator(".msg[data-id]").last();
  await expect(dernier).toContainText(/Message vocal\.(webm|ogg|m4a)/);
  await expect(dernier.getByRole("button", { name: /^Écouter/ })).toBeVisible();
});

test("jeter un enregistrement : rien ne part, la saisie reprend le focus (#964)", async ({ page, depart }) => {
  await fauxMicro(page);
  await ouvrirDemo(page, depart);
  test.skip(await sansEnregistreur(page), "pas de MediaRecorder dans ce navigateur");
  const avant = await page.getByRole("main").locator(".msg[data-id]").count();
  await page.getByRole("button", { name: "Enregistrer un message vocal" }).click();
  await expect(enregistreur(page).getByRole("button", { name: "Arrêter" })).toBeFocused();
  await enregistreur(page).getByRole("button", { name: "Jeter" }).click();
  await expect(enregistreur(page)).toHaveCount(0);
  await expect(saisie(page)).toBeFocused();
  await expect(page.getByRole("main").locator(".msg[data-id]")).toHaveCount(avant);
});

test("micro refusé par le système : le dire, et rendre la zone de saisie (#964)", async ({ page, depart }) => {
  await fauxMicro(page, true);
  await ouvrirDemo(page, depart);
  test.skip(await sansEnregistreur(page), "pas de MediaRecorder dans ce navigateur");
  await page.getByRole("button", { name: "Enregistrer un message vocal" }).click();
  await expect(page.locator(".toast")).toContainText("Micro refusé");
  await expect(enregistreur(page)).toHaveCount(0);
  await expect(saisie(page)).toBeFocused();
});
