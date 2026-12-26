// Sous Windows, la capture d'écran est fermée à la page d'un onglet par la politique que l'app
// sert avec elle (`Permissions-Policy`, `src-tauri/src/coque/regles.rs`). Si WebView2 est trop
// ancien pour dire aussi la demande à l'app, c'est la seule barrière : elle doit donc valoir pour
// tous les cadres que la page se fabrique. Rien n'est demandé : l'essai lit ce que le moteur
// permet. Sur Mac, WebKit ignore cet en-tête : voir `src-tauri/examples/captures_onglet.rs`.

import { type Page } from "@playwright/test";
import { expect, test } from "./outils";

const FERMEE = "microphone=(), camera=(), display-capture=()";

/** Ce que la politique permet : à la page, puis à des cadres neufs atteints par leur rang. */
async function permis(page: Page, politique?: string) {
  await page.route("**/page.html", (route) =>
    route.fulfill({
      contentType: "text/html; charset=utf-8",
      headers: { "content-security-policy": "frame-src 'none'", ...(politique && { "permissions-policy": politique }) },
      body: "<!doctype html><body><p>Page d'essai</p>",
    }),
  );
  await page.goto("/page.html");
  return page.evaluate(async () => {
    type Politique = { featurePolicy: { allowsFeature(nom: string): boolean } };
    const lire = (vue: Window) => (vue.document as unknown as Politique).featurePolicy.allowsFeature("display-capture");
    const rendu = [lire(window)];
    for (const quoi of [{}, { srcdoc: "<p>a" }, { src: "https://ailleurs.invalid/" }, { allow: "display-capture *" }]) {
      const rang = window.length;
      const cadre: HTMLIFrameElement = document.body.appendChild(Object.assign(document.createElement("iframe"), quoi));
      rendu.push(lire(window[rang]));
      await new Promise((suite) => setTimeout(suite, 200));
      // Une fois l'adresse bloquée, le cadre peut être d'une autre origine : la page n'y touche plus.
      try {
        rendu.push(lire(window[rang]));
      } catch {
        rendu.push(false);
      }
      cadre.remove();
    }
    return rendu;
  });
}

test.skip(({ browserName }) => browserName !== "chromium", "cette politique ne vaut que dans le moteur de WebView2");

test("témoin : sans la politique, la page et ses cadres peuvent demander l'écran", async ({ page }) => {
  expect((await permis(page)).slice(0, 4)).toEqual([true, true, true, true]);
});

test("avec elle, ni la page ni aucun de ses cadres", async ({ page }) => {
  expect(await permis(page, FERMEE)).toEqual(Array(9).fill(false));
});
