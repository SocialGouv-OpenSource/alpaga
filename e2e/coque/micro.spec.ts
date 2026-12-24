// Ce que `src-tauri/src/coque/micro.js` ferme à la page d'un onglet qui a droit au micro, pas
// à la caméra, et le passage qui lui reste, dans un vrai WebKit : le moteur de l'app sur le Mac.
// L'essai regarde seulement si `getUserMedia` est encore celui du moteur ; il ne l'appelle jamais.
//
// Une page sans droit à rien n'a pas ce script : l'app coupe tout dans WebKit, par un réglage que
// ce navigateur n'offre pas (`src-tauri/examples/captures_onglet.rs`).
//
// La limite est écrite dans le contrat (`src-tauri/src/coque/declaration.rs`, `Permission`).
// Si elle se ferme ou s'élargit, cet essai échoue : le contrat est alors à relire.

import { type Page } from "@playwright/test";
import { expect, test } from "./outils";

/** Les deux noms sont ceux que le moteur remplace dans le script : le micro, pas la caméra. */
const SCRIPT = `<script>var __MICRO__ = true, __CAMERA__ = false;</script><script src="/micro.js"></script>`;

/** Les cadres qu'une page peut se fabriquer. Sa politique de contenu bloque l'adresse du dernier. */
const CADRES = {
  vide: {},
  "avec contenu": { srcdoc: "<p>Contenu</p>" },
  "avec adresse": { src: "/cadre.html" },
  "avec adresse bloquée": { src: "https://ailleurs.invalid/" },
};

type Chemin = "contentWindow" | "contentDocument" | "window[0]";

/**
 * Ouvre une page d'essai. Le script est au début de chaque page servie, comme l'app le pose au
 * début de chaque document chargé. Pas par `addInitScript` : Playwright le pose aussi dans un
 * cadre qui n'a encore rien chargé, ce que l'app ne fait pas, et la limite ne se verrait plus.
 * Un cadre vide, lui, a le script dans l'app dès qu'il est posé, et pas ici : son rang n'est
 * donc pas essayé.
 */
async function poser(page: Page, script: string) {
  await page.route("**/micro.js", (route) => route.fulfill({ path: "src-tauri/src/coque/micro.js" }));
  await page.route("**/*.html", (route) =>
    route.fulfill({
      contentType: "text/html; charset=utf-8",
      headers: { "content-security-policy": "frame-src 'self'" },
      body: `<!doctype html>${script}<body><p>Page d'essai</p>`,
    }),
  );
  await page.goto("/page.html");
}

/** La page a-t-elle encore la fonction du moteur, qui demande tout ? */
const dansLaPage = (page: Page) => page.evaluate(() => /native code/.test(String(MediaDevices.prototype.getUserMedia)));

/** Et par un cadre neuf : aussitôt après l'avoir posé, puis une fois son chargement fini. */
const parUnCadre = (page: Page, cadre: { src?: string; srcdoc?: string }, chemin: Chemin) =>
  page.evaluate(
    async ([cadre, chemin]) => {
      const element = Object.assign(document.createElement("iframe"), cadre);
      const fini = new Promise((suite) => element.addEventListener("load", suite));
      const present = () => {
        const vue =
          chemin === "contentWindow"
            ? element.contentWindow
            : chemin === "contentDocument"
              ? element.contentDocument!.defaultView
              : window[0];
        return /native code/.test(String((vue as Window & typeof globalThis).MediaDevices.prototype.getUserMedia));
      };
      document.body.append(element);
      const aussitot = present();
      await fini;
      return { aussitot, ensuite: present() };
    },
    [cadre, chemin] as const,
  );

test.describe("onglet avec le micro, sans la caméra", () => {
  test.skip(({ browserName }) => browserName !== "webkit", "ce script n'est posé que sur Mac, dans WebKit");

  // Sans ce témoin, les essais d'après passeraient à vide dans un moteur sans micro.
  test("témoin : sans le script, tout est ouvert", async ({ page }) => {
    await poser(page, "");
    expect(await dansLaPage(page)).toBe(true);
    for (const [nom, cadre] of Object.entries(CADRES)) {
      for (const chemin of ["contentWindow", "contentDocument", "window[0]"] as const) {
        expect(await parUnCadre(page, cadre, chemin), `cadre ${nom}, ${chemin}`).toEqual({ aussitot: true, ensuite: true });
        await page.reload();
      }
    }
  });

  test("la page n'a plus la fonction du moteur", async ({ page }) => {
    await poser(page, SCRIPT);
    expect(await dansLaPage(page)).toBe(false);
  });

  for (const [nom, cadre] of Object.entries(CADRES)) {
    test(`un cadre ${nom} est fermé dès que la page le regarde`, async ({ page }) => {
      await poser(page, SCRIPT);
      for (const chemin of ["contentWindow", "contentDocument"] as const) {
        expect(await parUnCadre(page, cadre, chemin), chemin).toEqual({ aussitot: false, ensuite: false });
        await page.reload();
      }
    });

    if (nom === "vide") continue;
    test(`limite connue : un cadre ${nom}, atteint par son rang avant d'avoir rien chargé, est ouvert`, async ({ page }) => {
      await poser(page, SCRIPT);
      expect((await parUnCadre(page, cadre, "window[0]")).aussitot).toBe(true);
    });
  }

  test("limite connue : elle dure quand la politique bloque l'adresse, et finit au chargement sinon", async ({ page }) => {
    await poser(page, SCRIPT);
    expect((await parUnCadre(page, CADRES["avec adresse bloquée"], "window[0]")).ensuite).toBe(true);
    await page.reload();
    expect((await parUnCadre(page, CADRES["avec adresse"], "window[0]")).ensuite).toBe(false);
  });
});
