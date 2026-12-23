// Sous Windows, la dictée du navigateur est retirée aux pages d'onglet par une option de
// démarrage de WebView2 (`src-tauri/src/coque/vue/webview2.rs`). L'essai lit cette option dans
// le code de l'app et la donne à Chromium : il dit ce qu'elle y fait, pas ce que WebView2 en
// fait. Rien n'est écouté : il regarde seulement si les deux noms existent.

import { type Page } from "@playwright/test";
import { expect, test } from "./outils";

/** L'option telle que l'app la passe à WebView2. */
async function option(page: Page) {
  await page.route("**/webview2.rs", (route) => route.fulfill({ path: "src-tauri/src/coque/vue/webview2.rs", contentType: "text/plain" }));
  await page.goto("/");
  const source = await page.evaluate(() => fetch("/webview2.rs").then((reponse) => reponse.text()));
  return source.match(/--disable-blink-features=[\w,]+/)![0];
}

test.skip(({ browserName }) => browserName !== "chromium", "cette option ne vaut que dans le moteur de WebView2");

for (const [quoi, avec, type] of [
  ["témoin : sans l'option, la dictée est là", false, "function"],
  ["avec elle, aucun des deux noms, ni dans la page ni dans ses cadres", true, "undefined"],
] as const) {
  test(quoi, async ({ page, playwright }) => {
    const navigateur = await playwright.chromium.launch({ args: avec ? [await option(page)] : [] });
    try {
      const vierge = await navigateur.newPage();
      const noms = await vierge.evaluate(() => {
        type Dictee = { webkitSpeechRecognition?: unknown; SpeechRecognition?: unknown };
        const lire = (vue: unknown) => [typeof (vue as Dictee).webkitSpeechRecognition, typeof (vue as Dictee).SpeechRecognition];
        const cadre = document.body.appendChild(document.createElement("iframe"));
        return [lire(window), lire(window[0]), lire(cadre.contentWindow)];
      });
      expect(noms).toEqual(Array(3).fill([type, type]));
    } finally {
      await navigateur.close();
    }
  });
}
