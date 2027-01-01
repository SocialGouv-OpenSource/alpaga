// Aucun son ne sort d'un essai (#1617) : la mise en sourdine de `rendreMuet`
// (e2e/outils.ts), posée sur chaque page, tient — prouvée avec le fichier silencieux
// de `silence()`, sans jamais de son audible. WebKit joue le son même sans fenêtre, et
// un relevé répété d'un message vocal rejouait sans fin une note de 440 Hz. Ce fichier
// est dans `commun` : il passe sous Chromium comme sous WebKit.
import { expect, silence, test } from "../outils";

test("aucun son ne peut sortir d'un essai", async ({ page, depart }) => {
  await page.goto(depart);
  const etat = await page.evaluate(async (wav) => {
    type Fenetre = { __volumeReel: (el: HTMLMediaElement) => number; __gainVersSortie?: { gain: { value: number } } };
    const w = window as unknown as Fenetre;
    const src = `data:audio/wav;base64,${wav}`;

    // Volume réel à l'instant où l'élément joue. À défaut de « playing » (la politique de
    // lecture automatique du moteur peut la refuser), après un court délai : le volume
    // réel a de toute façon déjà été mis à zéro, par loadstart ou par le `play()` enveloppé.
    const volumeEnJouant = (el: HTMLMediaElement) =>
      new Promise<number>((resolve) => {
        const lire = () => resolve(w.__volumeReel(el));
        el.addEventListener("playing", lire, { once: true });
        setTimeout(lire, 3000);
      });

    // 1) new Audio(), volume monté à fond : volume réel nul, `muted` et `.volume` voulu intacts.
    const regle = new Audio();
    regle.volume = 1;
    const media = { reel: w.__volumeReel(regle), voulu: regle.volume, muted: regle.muted };

    // 2) Lecture automatique dans la page (ne passe pas par play()).
    const auto = document.createElement("audio");
    auto.src = src;
    auto.autoplay = true;
    document.body.append(auto);
    const autoReel = await volumeEnJouant(auto);
    auto.remove();

    // 3) Élément hors de la page, lu par play().
    const horsPage = document.createElement("audio");
    horsPage.src = src;
    const horsEnJeu = volumeEnJouant(horsPage);
    await horsPage.play().catch(() => {});
    const horsReel = await horsEnJeu;

    // 4) new Audio() sans toucher au volume.
    const neuf = new Audio(src);
    const neufEnJeu = volumeEnJouant(neuf);
    await neuf.play().catch(() => {});
    const neufReel = await neufEnJeu;

    // 5) Web Audio : vers la sortie → gain nul ; vers un flux (le faux micro) → signal gardé.
    const contexte = new AudioContext();
    contexte.createOscillator().connect(contexte.destination);
    const gainSortie = w.__gainVersSortie?.gain.value;
    w.__gainVersSortie = undefined;
    contexte.createOscillator().connect(contexte.createMediaStreamDestination());
    const microPreserve = w.__gainVersSortie === undefined;

    // 6) Débrancher de la sortie : accepté une fois, puis refusé comme sans la sourdine.
    const source = contexte.createOscillator();
    source.connect(contexte.destination);
    const debrancher = () => {
      try {
        source.disconnect(contexte.destination);
        return "débranché";
      } catch (e) {
        return (e as DOMException).name;
      }
    };
    const debranchements = [debrancher(), debrancher()];
    void contexte.close();

    return { media, autoReel, horsReel, neufReel, gainSortie, microPreserve, debranchements };
  }, silence(0.2));

  expect(etat.media.reel, "new Audio() volume monté : volume réel nul").toBe(0);
  expect(etat.media.voulu, "la valeur voulue de .volume reste lisible").toBe(1);
  expect(etat.media.muted, "muted n'est pas touché par la sourdine").toBe(false);
  expect(etat.autoReel, "lecture automatique dans la page : volume réel nul").toBe(0);
  expect(etat.horsReel, "élément hors de la page lu par play() : volume réel nul").toBe(0);
  expect(etat.neufReel, "new Audio() sans réglage du volume : volume réel nul").toBe(0);
  expect(etat.gainSortie, "Web Audio vers la sortie : gain nul").toBe(0);
  expect(etat.microPreserve, "oscillateur vers un flux : signal gardé").toBe(true);
  expect(etat.debranchements, "débrancher de la sortie").toEqual(["débranché", "InvalidAccessError"]);
});

test("la synthèse vocale du navigateur ne dit rien, et finit quand même (#1633)", async ({ page, depart }) => {
  await page.goto(depart);
  const lecture = await page.evaluate(async () => {
    if (!window.speechSynthesis) return null;
    // Sans la sourdine, rien ne s'entendrait non plus : rien n'est lu, et seulement à volume nul.
    if (/native code/.test(String(window.speechSynthesis.speak))) return "la vraie synthèse vocale";
    const phrase = new SpeechSynthesisUtterance(" ");
    phrase.volume = 0;
    const suite: string[] = [];
    phrase.onstart = () => suite.push("début");
    await new Promise<void>((fini) => {
      phrase.onend = () => fini(void suite.push("fin"));
      window.speechSynthesis.speak(phrase);
    });
    return suite;
  });
  test.skip(lecture === null, "ce moteur n'a pas de synthèse vocale");
  expect(lecture).toEqual(["début", "fin"]);
});

for (const options of ["", "noopener"]) {
  test(`une fenêtre ouverte par la page est muette aussi${options && `, avec « ${options} »`} (#1633)`, async ({ page, depart }) => {
    await page.goto(depart);
    const [fenetre] = await Promise.all([
      page.waitForEvent("popup"),
      page.evaluate((options) => void window.open(location.href, "_blank", options), options),
    ]);
    await fenetre.waitForLoadState();
    const sorties = await fenetre.evaluate(async (wav) => {
      const w = window as unknown as { __volumeReel?: (el: HTMLMediaElement) => number; __gainVersSortie?: GainNode };
      const reel = w.__volumeReel;
      if (!reel) return "la fenêtre n'est pas muette";
      // Lecture automatique : elle ne passe ni par `new Audio()` ni par `play()`.
      const seul = document.createElement("audio");
      const enJouant = new Promise<number>((suite) => {
        seul.addEventListener("playing", () => suite(reel(seul)), { once: true });
        setTimeout(() => suite(reel(seul)), 3000);
      });
      document.body.append(Object.assign(seul, { src: `data:audio/wav;base64,${wav}`, autoplay: true }));
      const son = new Audio();
      son.volume = 1;
      const contexte = new AudioContext();
      contexte.createOscillator().connect(contexte.destination);
      void contexte.close();
      return { volume: reel(son), auto: await enJouant, gain: w.__gainVersSortie?.gain.value };
    }, silence(0.2));
    expect(sorties).toEqual({ volume: 0, auto: 0, gain: 0 });
  });
}
