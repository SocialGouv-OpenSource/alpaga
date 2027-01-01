// Sous Windows, la dictée du navigateur est retirée aux pages d'onglet deux fois : par une option de
// démarrage de WebView2, et par un script posé avant la page (`src-tauri/src/coque/vue/webview2.rs`).
// L'essai lit les deux dans le code de l'app et les donne à Chromium, l'un sans l'autre : il dit ce
// qu'ils y font, pas ce que WebView2 en fait. Rien n'est écouté : il regarde seulement si les deux
// noms existent.

import { type Page } from "@playwright/test";
import { expect, pageMuette, test } from "./outils";

/** L'option et le script, tels que l'app les passe à WebView2. */
async function verrous(page: Page) {
  await page.route("**/rust/*", (route) => {
    const nom = route.request().url().split("/").pop()!;
    return route.fulfill({ path: `src-tauri/src/coque/${nom.endsWith(".rs") ? "vue/" : ""}${nom}`, contentType: "text/plain" });
  });
  await page.goto("/");
  const lire = (nom: string) => page.evaluate((nom) => fetch(`/rust/${nom}`).then((reponse) => reponse.text()), nom);
  const source = await lire("webview2.rs");
  // « false » : dans tous les cadres, pas seulement dans la page.
  const [, nom] = source.match(/\.with_initialization_script_for_main_only\((\w+), false\)/) ?? [];
  const [, fichier] = source.match(new RegExp(`const ${nom}: &str = include_str!\\("\\.\\./([\\w-]+\\.js)"\\);`)) ?? [];
  return {
    option: source.match(/--disable-blink-features=[\w,]+/)![0],
    script: fichier ? await lire(fichier) : "",
  };
}

test.skip(({ browserName }) => browserName !== "chromium", "ces verrous ne valent que dans le moteur de WebView2");

for (const [quoi, verrou, type] of [
  ["témoin : sans verrou, la dictée est là", null, "function"],
  ["avec l'option seule, aucun des deux noms, ni dans la page ni dans ses cadres", "option", "undefined"],
  ["avec le script seul, aucun des deux noms, ni dans la page ni dans ses cadres", "script", "undefined"],
] as const) {
  test(quoi, async ({ page, playwright }) => {
    const { option, script } = await verrous(page);
    const navigateur = await playwright.chromium.launch({ args: verrou === "option" ? [option] : [] });
    try {
      const vierge = await pageMuette(navigateur);
      if (verrou === "script") await vierge.addInitScript(script);
      // Une page chargée après le script, comme dans l'app.
      await vierge.goto("data:text/html,<p>page");
      const noms = await vierge.evaluate(async () => {
        type Dictee = { webkitSpeechRecognition?: unknown; SpeechRecognition?: unknown };
        const lire = (vue: unknown) => [typeof (vue as Dictee).webkitSpeechRecognition, typeof (vue as Dictee).SpeechRecognition];
        const cadre = (ou: Document) => ou.body.appendChild(ou.createElement("iframe"));
        const lus = { page: lire(window) } as Record<string, string[]>;
        // Un cadre neuf, regardé aussitôt : par lui, puis par son rang.
        const premier = cadre(document);
        lus["cadre neuf"] = lire(premier.contentWindow);
        cadre(document);
        lus["cadre neuf, par son rang"] = lire(window[1]);
        lus["cadre dans un cadre"] = lire(cadre(premier.contentDocument!).contentWindow);
        const ecrit = cadre(document);
        const charge = new Promise((fini) => (ecrit.onload = fini));
        ecrit.srcdoc = "<p>cadre";
        await charge;
        lus["cadre chargé"] = lire(ecrit.contentWindow);
        return lus;
      });
      for (const [ou, vus] of Object.entries(noms)) expect(vus, ou).toEqual([type, type]);
      expect(Object.keys(noms)).toHaveLength(5);
    } finally {
      await navigateur.close();
    }
  });
}
