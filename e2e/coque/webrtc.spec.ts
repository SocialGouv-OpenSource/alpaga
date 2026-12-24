// Une page d'onglet sans réseau n'a pas WebRTC : la politique servie avec elle (`connect-src`) ne le
// ferme pas. Sous Windows, un script posé avant la page le retire (`src-tauri/src/coque/webrtc.js`,
// `vue/webview2.rs`). L'essai donne ce script à Chromium : il dit ce qu'il y fait, pas ce que WebView2
// en fait. Aucune connexion ne s'ouvre : il regarde seulement si les deux noms existent. Sur Mac, un
// réglage de WebKit fait le même travail : voir `src-tauri/examples/captures_onglet.rs`.

import { expect, test } from "./outils";

test.skip(({ browserName }) => browserName !== "chromium", "ce script ne sert que dans le moteur de WebView2");

for (const [quoi, script, type] of [
  ["témoin : sans le script, une page sans réseau a WebRTC, et ses cadres aussi", false, "function"],
  ["avec le script, aucun des deux noms, ni dans la page ni dans ses cadres", true, "undefined"],
] as const) {
  test(quoi, async ({ page }) => {
    if (script) await page.addInitScript({ path: "src-tauri/src/coque/webrtc.js" });
    // La politique d'un onglet sans réseau, sous Windows (`reseau.rs`).
    const politique = "default-src 'none'; connect-src 'self'; frame-src 'none'; sandbox allow-scripts allow-same-origin";
    await page.route("**/page.html", (route) =>
      route.fulfill({
        contentType: "text/html; charset=utf-8",
        headers: { "content-security-policy": politique },
        body: "<!doctype html><body><p>Page d'essai</p>",
      }),
    );
    await page.goto("/page.html");
    const vus = await page.evaluate(async () => {
      const lire = (vue: Window | null) => {
        // Une fois son adresse bloquée, le cadre peut être d'une autre origine : la page n'y touche plus.
        try {
          const noms = vue as unknown as Record<string, unknown>;
          return ["RTCPeerConnection", "webkitRTCPeerConnection"].map((nom) => typeof noms[nom]);
        } catch {
          return "hors d'atteinte";
        }
      };
      const lus: Record<string, unknown> = { page: lire(window) };
      for (const [nom, quoi] of Object.entries({ vide: {}, écrit: { srcdoc: "<p>a" }, bloqué: { src: "https://ailleurs.invalid/" } })) {
        const rang = window.length;
        const cadre: HTMLIFrameElement = document.body.appendChild(Object.assign(document.createElement("iframe"), quoi));
        lus[`cadre ${nom}, aussitôt`] = lire(window[rang]);
        if (nom === "vide") lus["cadre dans un cadre"] = lire(cadre.contentDocument!.body.appendChild(cadre.contentDocument!.createElement("iframe")).contentWindow);
        await new Promise((suite) => setTimeout(suite, 200));
        lus[`cadre ${nom}, ensuite`] = lire(window[rang]);
        cadre.remove();
      }
      return lus;
    });
    const { "cadre bloqué, ensuite": bloque, ...atteints } = vus;
    expect(bloque).toBe("hors d'atteinte");
    expect(Object.keys(atteints)).toHaveLength(7);
    for (const [ou, types] of Object.entries(atteints)) expect(types, ou).toEqual([type, type]);
  });
}
