// Aucun son ne sort d'un essai (#1617) : la mise en sourdine de `rendreMuet`
// (e2e/outils.ts), posée sur chaque page, tient — prouvée sans jouer de son.
// WebKit joue le son même sans fenêtre, et un relevé répété d'un message vocal
// rejouait sans fin une note de 440 Hz dans les haut-parleurs du poste. Ce fichier
// est dans `commun` : il passe sous Chromium comme sous WebKit.
import { expect, test } from "../outils";

test("aucun son ne peut sortir d'un essai", async ({ page, depart }) => {
  await page.goto(depart);
  const etat = await page.evaluate(() => {
    type Fenetre = { __volumeReel: (el: HTMLMediaElement) => number; __gainVersSortie?: { gain: { value: number } } };
    const w = window as unknown as Fenetre;

    // Média : le volume réel reste nul même monté à fond ; `muted` et la valeur
    // voulue de `.volume` restent intacts (des essais les lisent).
    const audio = new Audio();
    audio.volume = 1;
    const media = { reel: w.__volumeReel(audio), voulu: audio.volume, muted: audio.muted };

    // Web Audio : ce qui va vers la sortie passe par un gain nul. L'oscillateur
    // n'est pas démarré : rien ne joue.
    const contexte = new AudioContext();
    contexte.createOscillator().connect(contexte.destination);
    const gainSortie = w.__gainVersSortie?.gain.value;

    // Un oscillateur relié à un flux (le faux micro de message-vocal) garde son
    // signal : aucun gain n'est posé sur ce chemin.
    w.__gainVersSortie = undefined;
    const flux = contexte.createMediaStreamDestination();
    contexte.createOscillator().connect(flux);
    const microPreserve = w.__gainVersSortie === undefined;

    void contexte.close();
    return { media, gainSortie, microPreserve };
  });

  expect(etat.media.reel, "le volume réel d'un média doit être nul").toBe(0);
  expect(etat.media.voulu, "la valeur voulue de .volume reste lisible").toBe(1);
  expect(etat.media.muted, "muted n'est pas touché par la sourdine").toBe(false);
  expect(etat.gainSortie, "la sortie Web Audio doit passer par un gain nul").toBe(0);
  expect(etat.microPreserve, "un oscillateur relié à un flux garde son signal").toBe(true);
});
