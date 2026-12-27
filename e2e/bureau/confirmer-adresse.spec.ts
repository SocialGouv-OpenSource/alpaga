// Fenêtre de confirmation de l'adresse du service de synthèse (#1033), dans de vrais
// moteurs : ce que jsdom ne voit pas. Le serveur à confirmer reste entier et en vue au
// chargement, même long, même dans une fenêtre réduite ou zoomée ; les boutons ne
// décident qu'après le temps de lecture, réarmé quand la fenêtre change de taille. La
// page réelle (build de `dist/`), avec les commandes de Tauri remplacées par un double.

import type { Page } from "@playwright/test";
import { expect, test } from "../outils";

/** Un serveur valide pour le DNS, aux étiquettes de 63 caractères sans tiret. */
const HOTE_LONG = `${"a".repeat(63)}.${"b".repeat(63)}.collecte.example`;
/** Une adresse à la limite du moteur (256 caractères), sur ce serveur. */
const ADRESSE_LONGUE = `https://${HOTE_LONG}/${"v1/".repeat(40)}`.slice(0, 256);

type Appel = { cmd: string; args: unknown };

/** Ouvre la page, le moteur remplacé par un double qui note les appels. */
async function ouvrir(page: Page, attente: { baseUrl: string; confirmed: string | null; token: string }) {
  await page.addInitScript((pending) => {
    const calls: Appel[] = [];
    Object.assign(window, {
      __appels: calls,
      __TAURI_INTERNALS__: {
        metadata: {
          currentWindow: { label: "digest-confirm" },
          currentWebview: { label: "digest-confirm", windowLabel: "digest-confirm" },
        },
        transformCallback: () => 1,
        convertFileSrc: (path: string) => path,
        invoke: async (cmd: string, args: unknown) => {
          calls.push({ cmd, args });
          return cmd === "plugin:digest-confirm|pending" ? pending : null;
        },
      },
    });
  }, attente);
  await page.goto("/confirmer-adresse.html");
  await expect(page.locator("#confirm-body")).toHaveAttribute("aria-busy", "false");
}

const decisions = (page: Page) =>
  page.evaluate(() =>
    (window as unknown as { __appels: Appel[] }).__appels.filter((call) => call.cmd === "plugin:digest-confirm|decide"),
  );

/** Entièrement dans la vue, sans débordement horizontal de son contenu. */
async function enVue(page: Page, selecteur: string) {
  return page.locator(selecteur).evaluate((node) => {
    const box = node.getBoundingClientRect();
    return {
      dansLaVue: box.top >= 0 && box.bottom <= window.innerHeight && box.left >= 0 && box.right <= window.innerWidth,
      deborde: node.scrollWidth > node.clientWidth,
    };
  });
}

for (const [nom, taille] of [
  ["taille d'ouverture", { width: 600, height: 560 }],
  ["taille minimale", { width: 440, height: 420 }],
  // Zoom à 300 % de la taille minimale : la même place, en pixels CSS.
  ["zoom à 300 %", { width: 147, height: 140 }],
] as const) {
  test(`serveur long, ${nom} : entier, en vue, sans défilement`, async ({ page }) => {
    expect(ADRESSE_LONGUE.length).toBe(256);
    await page.setViewportSize(taille);
    await ouvrir(page, { baseUrl: ADRESSE_LONGUE, confirmed: "https://ia.exemple.fr/v1", token: "t" });
    expect(await page.evaluate(() => window.scrollY)).toBe(0);
    await expect(page.locator("h1")).toBeFocused();
    const hote = page.locator(".confirm-host");
    await expect(hote).toHaveText(HOTE_LONG);
    expect((await enVue(page, ".confirm-host")).deborde).toBe(false);
    // Rien ne déborde de la page en largeur : le bouton porte le serveur entier.
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
    await expect(page.getByRole("button", { name: `Confirmer ${HOTE_LONG}` })).toBeAttached();
    if (taille.width >= 440) {
      expect(await enVue(page, "h1")).toEqual({ dansLaVue: true, deborde: false });
      expect((await enVue(page, ".confirm-host")).dansLaVue).toBe(true);
    } else {
      // Zoomée, la page commence par le titre : le haut reste en vue, rien n'a défilé.
      expect((await page.locator("h1").boundingBox())?.y ?? -1).toBeGreaterThanOrEqual(0);
    }
  });
}

/** `ARM_MS` de `src/confirmer-adresse.ts`, le temps de lecture. */
const LECTURE_MS = 1000;

test("un clic avant le temps de lecture, ou juste après un changement de taille, ne décide rien", async ({ page }) => {
  // Le temps de la page ne passe qu'à la demande : les gestes de l'essai, même lents
  // sur une machine chargée, ne laissent pas s'écouler le temps de lecture. Arrêtée
  // avant le chargement, l'horloge le reste pour la page ouverte ensuite.
  const ouverture = Date.UTC(2026, 0, 5, 9, 0);
  await page.clock.install({ time: ouverture });
  await page.clock.pauseAt(ouverture + 60_000);
  await page.setViewportSize({ width: 600, height: 560 });
  await ouvrir(page, { baseUrl: "https://collecte.exemple.net/v1", confirmed: null, token: "jeton" });
  await page.locator("#confirm-key").fill("cle-saisie");
  const confirmer = page.getByRole("button", { name: "Confirmer collecte.exemple.net" });
  // `force` : cliquer sans attendre que Playwright juge le bouton actif.
  await confirmer.click({ force: true });
  expect(await decisions(page)).toEqual([]);
  await expect(page.locator("#confirm-status")).toContainText("Lisez l’adresse avant de décider");
  // Une milliseconde avant la fin du temps de lecture, un clic ne décide toujours rien.
  await page.clock.runFor(LECTURE_MS - 1);
  await confirmer.click({ force: true });
  expect(await decisions(page)).toEqual([]);
  await page.clock.runFor(1);
  await expect(confirmer).not.toHaveAttribute("aria-disabled", "true");
  // La fenêtre change de taille, comme sous un zoom : le temps de lecture repart.
  await page.setViewportSize({ width: 580, height: 540 });
  await expect(confirmer).toHaveAttribute("aria-disabled", "true");
  await confirmer.click({ force: true });
  expect(await decisions(page)).toEqual([]);
  await page.clock.runFor(LECTURE_MS);
  await expect(confirmer).not.toHaveAttribute("aria-disabled", "true");
  await confirmer.click();
  await expect.poll(() => decisions(page)).toEqual([
    { cmd: "plugin:digest-confirm|decide", args: { token: "jeton", confirm: true, key: "cle-saisie" } },
  ]);
});
