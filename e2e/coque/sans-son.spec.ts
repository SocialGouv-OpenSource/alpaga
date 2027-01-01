// Aucun son ne sort d'une page de ces essais (#1618) : ni de celle de `test`, ni d'une page créée à
// la main par `pageMuette`, ni d'une fenêtre ouverte par l'une d'elles (#1633). La sourdine est celle
// du chat (`rendreMuet`, `e2e/outils.ts`), que `e2e/commun/sans-son.spec.ts` éprouve en détail. Rien
// ne s'entendrait sans elle non plus : le fichier lu est un silence, et l'oscillateur ne démarre pas.
//
// Qu'aucun essai du dossier ne crée de page autrement se lit dans les fichiers :
// `src/coque/essais-muets.test.ts`.

import { type Page } from "@playwright/test";
import { silence } from "../outils";
import { expect, pageMuette, test } from "./outils";

/** Ce qui sortirait de la page : le volume réel de chaque son au moment où il joue, et le gain vers la sortie. */
async function sorties(page: Page) {
  await page.goto("data:text/html,<p>page");
  return page.evaluate(async (wav) => {
    // Posés par la sourdine : sans elle, ils manquent.
    const w = window as unknown as { __volumeReel?: (el: HTMLMediaElement) => number; __gainVersSortie?: GainNode };
    if (!w.__volumeReel) return "la page n'est pas muette";
    const reel = w.__volumeReel;
    const src = `data:audio/wav;base64,${wav}`;
    // Le moteur peut refuser la lecture automatique : le volume se lit alors après un délai.
    const enJouant = (el: HTMLMediaElement) =>
      new Promise<number>((suite) => {
        el.addEventListener("playing", () => suite(reel(el)), { once: true });
        setTimeout(() => suite(reel(el)), 3000);
      });
    const seul = document.body.appendChild(Object.assign(document.createElement("audio"), { src, autoplay: true }));
    const demande = new Audio(src);
    demande.volume = 1;
    const volumes = Promise.all([enJouant(seul), enJouant(demande)]);
    await demande.play().catch(() => {});

    const son = new AudioContext();
    son.createOscillator().connect(son.destination);
    const gain = w.__gainVersSortie?.gain.value;
    w.__gainVersSortie = undefined;
    // Le micro simulé du PARC est un flux : rien ne doit se mettre devant.
    son.createOscillator().connect(son.createMediaStreamDestination());
    const micro = w.__gainVersSortie === undefined ? "intact" : "coupé";
    void son.close();
    return { volumes: await volumes, gain, micro };
  }, silence(0.2));
}

const MUETTE = { volumes: [0, 0], gain: 0, micro: "intact" };

test("la page des essais est muette", async ({ page }) => {
  expect(await sorties(page)).toEqual(MUETTE);
});

test("une fenêtre ouverte par la page l'est aussi (#1633)", async ({ page }) => {
  const [fenetre] = await Promise.all([page.waitForEvent("popup"), page.evaluate(() => void window.open("about:blank"))]);
  expect(await sorties(fenetre)).toEqual(MUETTE);
});

test("une page créée à la main l'est aussi, dans un navigateur ou dans un contexte", async ({ browser }) => {
  const contexte = await browser.newContext();
  for (const page of [await pageMuette(browser), await pageMuette(contexte)]) {
    expect(await sorties(page)).toEqual(MUETTE);
    await page.close();
  }
  await contexte.close();
});
