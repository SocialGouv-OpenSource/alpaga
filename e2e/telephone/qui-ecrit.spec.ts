// « … écrit… » au téléphone (#605), en mode démo : la ligne se pose sur le bas de la conversation,
// au-dessus de la zone de saisie. Elle ne cache rien du dernier message, à la taille normale comme
// avec un texte agrandi, et son arrivée ne déplace ni la conversation ni la zone de saisie (#1645).
// Les noms qu'elle montre ont leur essai au bureau (`bureau/qui-ecrit.spec.ts`).
import type { Page } from "@playwright/test";
import { expect, immobile, ouvrirDemo, test } from "../outils";

/** Ouvre #général et y envoie deux messages : le second, collé au premier, a la plus petite marge. */
async function deuxMessages(page: Page, depart: string) {
  await ouvrirDemo(page, depart);
  await page.getByRole("button", { name: /^général(,|$)/ }).tap();
  const canal = page.getByRole("region", { name: "#général" });
  for (const texte of ["Bien reçu", "Je prépare la page"]) {
    await canal.getByRole("textbox", { name: /^Message dans/ }).fill(texte);
    await canal.getByRole("button", { name: "Envoyer" }).tap();
    await expect(canal.locator(".msg").last()).toContainText(texte);
  }
  await expect(canal.locator(".msg").last()).toHaveClass(/\bgrouped\b/);
  await immobile(page);
}

/** Le bas du dernier texte, le haut de la zone de saisie et, si elle est là, le haut de la ligne. */
const places = (page: Page) =>
  page.evaluate(() => {
    const haut = (selecteur: string) => document.querySelector(selecteur)?.getBoundingClientRect().top ?? null;
    const texte = document.createRange();
    texte.selectNodeContents([...document.querySelectorAll(".m-channel .msg .msg-body")].at(-1)!);
    const bas = Math.max(...[...texte.getClientRects()].map((r) => r.bottom));
    return { texte: bas, saisie: haut(".composer"), ligne: haut(".typing-line") };
  });

test("le dernier message se lit en entier sous la ligne, et rien ne bouge quand elle arrive (#1645)", async ({
  page,
  depart,
}) => {
  await deuxMessages(page, depart);
  const sans = await places(page);
  expect(sans.ligne).toBeNull();
  await deuxMessages(page, "/?ecrit=2");
  await expect(page.locator(".typing-line")).toHaveText("Karim Benali et Sophie Martin écrivent…");
  const avec = await places(page);
  expect(avec.ligne).toBeGreaterThanOrEqual(avec.texte);
  expect({ ...avec, ligne: null }).toEqual(sans);
});

for (const echelle of [1.24, 2]) {
  test(`Android, texte à ${echelle * 100} % : le dernier message se lit en entier sous la ligne (#1645)`, async ({
    page,
    browserName,
  }) => {
    test.skip(browserName !== "chromium", "l'échelle de police de la WebView d'Android, donc Chromium");
    await page.addInitScript((echelle) => {
      Object.assign(window, {
        AlpagaAndroid: {
          insets: () => JSON.stringify({ top: 0, right: 0, bottom: 0, left: 0, ime: false }),
          systemBars: () => undefined,
          fontScale: () => echelle,
        },
      });
    }, echelle);
    await page.setViewportSize({ width: 320, height: 660 });
    await deuxMessages(page, "/?ecrit=2");
    const { ligne, texte } = await places(page);
    expect(ligne).toBeGreaterThanOrEqual(texte);
  });
}
