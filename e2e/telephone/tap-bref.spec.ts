// Le garde des taps (#889). Sur une machine saturée, le navigateur lève le doigt d'un
// `tap` en retard : à partir de 450 ms, l'app y voit un appui long, à raison. L'essai
// échouait alors plus loin, sur une feuille inattendue. `tapBref`, appelé après chaque
// `tap`, le dit à cet endroit. Ici, le retard est fabriqué : un doigt posé, puis levé
// seulement une fois la feuille de l'appui long ouverte.
import { expect, ouvrirDemo, tapBref, test } from "../outils";

test("un tap tenu jusqu'à l'appui long est signalé comme tel", async ({ page, depart, browserName }) => {
  // Poser et lever le doigt en deux temps ne se commande que dans Chromium.
  test.skip(browserName !== "chromium", "toucher en deux temps : Chromium seulement");
  await ouvrirDemo(page, depart);
  const rangee = page.getByRole("region", { name: "Canaux" }).getByRole("button", { name: /^général(,|$)/ });
  const place = await rangee.boundingBox();
  if (!place) throw new Error("la rangée « général » n'est pas affichée");
  const navigateur = await page.context().newCDPSession(page);
  await navigateur.send("Input.dispatchTouchEvent", {
    type: "touchStart",
    touchPoints: [{ x: place.x + place.width / 2, y: place.y + place.height / 2 }],
  });
  await expect(page.getByRole("dialog", { name: "Options du canal" })).toBeVisible();
  await navigateur.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
  await expect(tapBref(page)).rejects.toThrow(/Le tap a duré \d+ ms.*appui long.*machine est trop chargée/s);
});

test("un tap ordinaire passe le garde", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await page.getByRole("region", { name: "Canaux" }).getByRole("button", { name: /^général(,|$)/ }).tap();
  await expect(page.getByRole("region", { name: "#général", exact: true })).toBeVisible();
  await expect(tapBref(page)).resolves.toBeUndefined();
});
