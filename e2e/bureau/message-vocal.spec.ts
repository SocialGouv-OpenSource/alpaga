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

/**
 * Lance l'enregistrement, et rend « Arrêter ». Si le navigateur refuse d'enregistrer le son de
 * synthèse, l'enregistreur le dit (« Enregistrement impossible ») : sous macOS, le WebKit de
 * Playwright le refuse (#964) ; l'essai est sauté avec l'erreur exacte, et le vrai micro
 * se vérifie en recette sur l'app Mac. Ailleurs, c'est un échec.
 */
async function demarrer(page: Page, browserName: string) {
  await page.getByRole("button", { name: "Enregistrer un message vocal" }).click();
  const arreter = enregistreur(page).getByRole("button", { name: "Arrêter" });
  const refus = page.locator(".toast").filter({ hasText: "Enregistrement impossible" });
  await expect(arreter.or(refus)).toBeVisible();
  if (await refus.isVisible()) {
    const erreur = (await refus.textContent()) ?? "";
    test.skip(browserName === "webkit" && process.platform === "darwin", `WebKit sous macOS : ${erreur}`);
    throw new Error(erreur);
  }
  return arreter;
}

/**
 * Le WebKit de Playwright sous macOS n'enregistre pas le son de synthèse : l'enregistrement y
 * reste suspendu, sans erreur ni « Arrêter » (file de fusion, décembre 2026). L'app Mac, elle,
 * utilise le WebKit du système et un vrai micro : la recette le vérifie.
 */
const sansSynthese = (browserName: string) => browserName === "webkit" && process.platform === "darwin";

/** Sans MediaRecorder (WebKitGTK), le bouton n'est pas proposé : rien à essayer. */
async function sansEnregistreur(page: Page) {
  return page.evaluate(() => typeof MediaRecorder === "undefined");
}

test("enregistrer, arrêter, réécouter puis envoyer un message vocal (#964)", async ({ page, depart, browserName }) => {
  test.skip(sansSynthese(browserName), "WebKit sous macOS n'enregistre pas le son de synthèse");
  await fauxMicro(page);
  await ouvrirDemo(page, depart);
  test.skip(await sansEnregistreur(page), "pas de MediaRecorder dans ce navigateur");
  const arreter = await demarrer(page, browserName);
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

test("jeter un enregistrement : rien ne part, la saisie reprend le focus (#964)", async ({ page, depart, browserName }) => {
  test.skip(sansSynthese(browserName), "WebKit sous macOS n'enregistre pas le son de synthèse");
  await fauxMicro(page);
  await ouvrirDemo(page, depart);
  test.skip(await sansEnregistreur(page), "pas de MediaRecorder dans ce navigateur");
  const avant = await page.getByRole("main").locator(".msg[data-id]").count();
  await expect(await demarrer(page, browserName)).toBeFocused();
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
