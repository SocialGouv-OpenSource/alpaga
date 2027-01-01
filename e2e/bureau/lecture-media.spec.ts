// Son ou vidéo d'un message (#779) : il se lit dans la conversation, après l'antivirus, sans
// téléchargement, avec nos propres commandes (#1484). Rien n'est demandé au moteur avant « Écouter ».
import type { Page } from "@playwright/test";
import { VIDEO } from "../video-essai";
import { contrastesFaibles, expect, focusAuClavier, joindre, ouvrirDemo, silence, test } from "../outils";

/** Envoie un son de `secondes` dans le canal ouvert, clique sur « Écouter », et rend le lecteur. */
const ecouter = (page: Page, secondes: number, dureeConnue = true) =>
  lire(page, { nom: "note-vocale.wav", type: "audio/wav", base64: silence(secondes) }, "Écouter", "Son", dureeConnue);
/** Pareil pour une vidéo de 30 secondes. */
const regarder = (page: Page) => lire(page, { nom: "visite.webm", type: "video/webm", base64: VIDEO }, "Regarder", "Vidéo");

async function ouvrirLecteur(page: Page, fichier: { nom: string; type: string; base64: string }, verbe: string, genre: string) {
  const zone = page.getByRole("main");
  await joindre(zone.locator('input[type="file"]'), [fichier]);
  // Entrée n'envoie que ce qui est déjà joint (#1034) : attendre le fichier dans la zone de saisie.
  await expect(zone.getByRole("button", { name: `Retirer ${fichier.nom}` })).toBeVisible();
  await zone.getByRole("textbox", { name: /^Message dans / }).press("Enter");
  const bouton = zone.getByRole("button", { name: `${verbe} ${fichier.nom}` });
  await bouton.click();
  await expect(bouton).toHaveCount(0);
  return zone.getByRole("group", { name: `${genre} ${fichier.nom}` });
}

/** Pareil, et attend que la lecture soit lancée. */
async function lire(
  page: Page,
  fichier: { nom: string; type: string; base64: string },
  verbe: string,
  genre: string,
  dureeConnue = true,
) {
  const lecteur = await ouvrirLecteur(page, fichier, verbe, genre);
  // Prêt : la durée est connue, et la lecture est partie d'elle-même (sans durée, elle attend encore la recherche).
  if (dureeConnue) await expect(lecteur).toContainText(" / ");
  await expect(lecteur.getByRole("button", { name: "Pause" })).toBeVisible();
  return lecteur;
}

test("un son envoyé s'écoute dans la conversation", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const lecteur = await ecouter(page, 20);
  await expect(lecteur.locator("audio")).toHaveAttribute("src", /^blob:/);
  // Le bouton parti, le focus passe au lecteur (RGAA 12.8), qui joue déjà.
  await expect(lecteur.getByRole("button", { name: "Pause" })).toBeFocused();
  await expect(lecteur).toContainText(/0:0[1-9] \/ 0:20/);
  // Le fichier reste aussi à télécharger.
  await expect(page.getByRole("main").getByRole("button", { name: "Télécharger note-vocale.wav" })).toBeVisible();
});

test("au clavier : lire, arrêter, se déplacer, couper le son (#1484)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const lecteur = await ecouter(page, 80);
  const position = lecteur.getByRole("slider", { name: "Position" });
  await page.keyboard.press("Enter");
  await expect(lecteur.getByRole("button", { name: "Lire" })).toBeFocused();

  await position.focus();
  for (const [touche, dit] of [
    ["Home", "0 seconde"],
    ["ArrowRight", "5 secondes"],
    ["ArrowUp", "10 secondes"],
    ["ArrowLeft", "5 secondes"],
    ["PageUp", "20 secondes"],
    ["PageDown", "5 secondes"],
    ["ArrowDown", "0 seconde"],
    ["ArrowLeft", "0 seconde"],
    ["End", "1 minute 20 secondes"],
  ]) {
    await page.keyboard.press(touche);
    await expect(position, touche).toHaveAttribute("aria-valuetext", `${dit} sur 1 minute 20 secondes`);
  }
  // Du bout, Espace relit depuis le début.
  await page.keyboard.press("Space");
  await expect(lecteur.getByRole("button", { name: "Pause" })).toBeVisible();
  await expect(lecteur).toContainText("0:00 / 1:20");

  const son = lecteur.locator("audio");
  await lecteur.getByRole("button", { name: "Couper le son" }).press("Enter");
  await expect(son).toHaveJSProperty("muted", true);
  await lecteur.getByRole("button", { name: "Rétablir le son" }).press("Enter");
  await expect(son).toHaveJSProperty("muted", false);
});

test("pendant la lecture, le curseur qui a le focus ne parle pas chaque seconde (#1484)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const lecteur = await ecouter(page, 60);
  const position = lecteur.getByRole("slider", { name: "Position" });
  await position.focus();
  const lu = () => position.evaluate((el: HTMLInputElement) => `${el.value} ${el.getAttribute("aria-valuetext")}`);
  const avant = await lu();
  const temps = () => lecteur.locator("audio").evaluate((el: HTMLAudioElement) => el.currentTime);
  const depuis = await temps();
  await expect.poll(temps).toBeGreaterThan(depuis + 2);
  expect(await lu()).toBe(avant);
  // Un lecteur d'écran avance le curseur de 3 à partir de cette valeur : la lecture avance d'autant.
  const joue = await temps();
  await position.evaluate((el: HTMLInputElement) => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(el, String(Number(el.value) + 3));
    el.dispatchEvent(new Event("input", { bubbles: true }));
  });
  expect(await temps()).toBeGreaterThanOrEqual(joue + 3);
});

test("à la souris : le curseur va où l'on clique, et suit quand on le glisse (#1484)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const lecteur = await ecouter(page, 60);
  await lecteur.getByRole("button", { name: "Pause" }).click();
  const temps = () => lecteur.locator("audio").evaluate((el: HTMLAudioElement) => el.currentTime);
  const boite = (await lecteur.getByRole("slider").boundingBox())!;
  const y = boite.y + boite.height / 2;
  await page.mouse.move(boite.x + boite.width / 2, y);
  await page.mouse.down();
  await expect.poll(temps).toBeGreaterThan(27);
  expect(await temps()).toBeLessThan(33);
  await page.mouse.move(boite.x + boite.width - 2, y, { steps: 5 });
  await page.mouse.up();
  expect(await temps()).toBeGreaterThan(57);
  await expect(lecteur).toContainText(/(0:5[789]|1:00) \/ 1:00/);
});

for (const theme of ["light", "dark"] as const) {
  test(`focus visible et contraste du lecteur, thème ${theme} (#1484)`, async ({ page, depart, suivant, precedent }) => {
    await page.emulateMedia({ colorScheme: theme });
    await ouvrirDemo(page, depart);
    const lecteur = await ecouter(page, 60);
    await page.keyboard.press("Enter");
    expect(await contrastesFaibles(page, ".media-player")).toEqual([]);
    for (const controle of [lecteur.getByRole("slider"), lecteur.getByRole("button", { name: "Couper le son" })]) {
      await focusAuClavier(page, controle, suivant, precedent);
      await expect(controle).toHaveCSS("outline-style", "solid");
      await expect(controle).toHaveCSS("outline-width", "2px");
    }
  });
}

for (const [cas, deplacement] of [
  ["introuvable au bout du fichier", true],
  ["d'un fichier où l'on ne peut pas se déplacer", false],
] as const) {
  test(`durée ${cas} : le son s'écoute quand même, depuis le début (#1484)`, async ({ page, depart }) => {
    await page.addInitScript((deplacement) => {
      Object.defineProperty(HTMLMediaElement.prototype, "duration", { get: () => Infinity });
      // Dans WebKit, une première lecture lancée pendant un déplacement peut rester bloquée (#1590).
      const { play } = HTMLMediaElement.prototype;
      const appels: boolean[] = [];
      Object.assign(window, { enDeplacement: appels });
      HTMLMediaElement.prototype.play = function () {
        appels.push(this.seeking);
        return play.call(this);
      };
      if (!deplacement) Object.defineProperty(HTMLMediaElement.prototype, "seekable", { get: () => ({ length: 0 }) });
    }, deplacement);
    await ouvrirDemo(page, depart);
    const lecteur = await ecouter(page, 60, false);
    // Pendant la recherche, la position est au bout (60) : attendre la vraie lecture, près du début.
    const pres = (el: HTMLAudioElement) => !el.paused && el.currentTime > 1 && el.currentTime < 20;
    await expect.poll(() => lecteur.locator("audio").evaluate(pres)).toBe(true);
    await expect(lecteur.getByRole("button", { name: "Pause" })).toBeVisible();
    const enDeplacement = await page.evaluate(() => (window as unknown as { enDeplacement: boolean[] }).enDeplacement);
    expect(enDeplacement).not.toContain(true);
    // Le temps écoulé, sans durée inventée.
    await expect(lecteur.locator(".media-time")).toHaveText(/^0:0[1-9]$/);
    await expect(lecteur.getByRole("slider")).toHaveAttribute("aria-valuetext", /^\d+ secondes?$/);
  });
}

test("au clavier, une touche part de la dernière position demandée, même si le navigateur rend l'ancienne (#1590)", async ({
  page,
  depart,
}) => {
  // WebKit sous Linux : juste après un déplacement, `currentTime` peut encore valoir l'ancienne position.
  await page.addInitScript(() => {
    const vrai = Object.getOwnPropertyDescriptor(HTMLMediaElement.prototype, "currentTime")!;
    let ancienne: number | null = null;
    Object.defineProperty(HTMLMediaElement.prototype, "currentTime", {
      get() {
        return ancienne ?? vrai.get!.call(this);
      },
      set(v: number) {
        ancienne = this.paused ? vrai.get!.call(this) : null;
        vrai.set!.call(this, v);
      },
    });
  });
  await ouvrirDemo(page, depart);
  const lecteur = await ecouter(page, 80);
  await lecteur.getByRole("button", { name: "Pause" }).click();
  const position = lecteur.getByRole("slider", { name: "Position" });
  for (const [touche, dit] of [
    ["Home", "0 seconde"],
    ["PageUp", "15 secondes"],
    ["PageUp", "30 secondes"],
    ["PageDown", "15 secondes"],
    ["ArrowRight", "20 secondes"],
  ]) {
    await position.press(touche);
    await expect(position).toHaveAttribute("aria-valuetext", `${dit} sur 1 minute 20 secondes`);
  }
  // Du bout, la lecture revient au début une seule fois, puis part.
  await position.press("End");
  await lecteur.getByRole("button", { name: "Lire" }).click();
  await expect.poll(() => lecteur.locator("audio").evaluate((el: HTMLAudioElement) => el.paused)).toBe(false);
});

/** Retient les fins de déplacement (`seeked`) après `retenir`, ou dès le départ ; `rendre` les donne. */
async function finsDeDeplacement(page: Page, desLeDepart = false) {
  await page.addInitScript((desLeDepart) => {
    const w = Object.assign(window, { retenir: desLeDepart, retenus: [] as EventTarget[] });
    document.addEventListener(
      "seeked",
      (e) => {
        if (!w.retenir || !e.target) return;
        e.stopImmediatePropagation();
        w.retenus.push(e.target);
      },
      true,
    );
  }, desLeDepart);
  const retenir = () => page.evaluate(() => void Object.assign(window, { retenir: true }));
  const rendre = async () => {
    await page.waitForFunction(() => (window as unknown as { retenus: EventTarget[] }).retenus.length > 0);
    await page.evaluate(() => {
      const w = window as unknown as { retenir: boolean; retenus: EventTarget[] };
      w.retenir = false;
      w.retenus.splice(0).forEach((son) => son.dispatchEvent(new Event("seeked")));
    });
  };
  return { retenir, rendre };
}

test("« Pause » pendant que la lecture attend la fin d'un déplacement : le son ne repart pas (#1590)", async ({ page, depart }) => {
  const { retenir, rendre } = await finsDeDeplacement(page);
  await ouvrirDemo(page, depart);
  const lecteur = await ecouter(page, 80);
  const lire = lecteur.getByRole("button", { name: "Lire" });
  const pause = lecteur.getByRole("button", { name: "Pause" });
  const enPause = () => lecteur.locator("audio").evaluate((el: HTMLAudioElement) => el.paused);
  await pause.click();

  // Du bout, « Lire » revient d'abord au début : le bouton dit déjà « Pause », et l'appuyer annule.
  await lecteur.getByRole("slider").press("End");
  await expect.poll(() => lecteur.locator("audio").evaluate((el: HTMLAudioElement) => el.seeking)).toBe(false);
  await retenir();
  await lire.click();
  await pause.click();
  await rendre();
  await expect(lire).toBeVisible();
  await page.waitForTimeout(500);
  expect(await enPause()).toBe(true);

  // Sans « Pause », la lecture part bien à l'arrivée.
  await lecteur.getByRole("slider").press("End");
  await expect.poll(() => lecteur.locator("audio").evaluate((el: HTMLAudioElement) => el.seeking)).toBe(false);
  await retenir();
  await lire.click();
  expect(await enPause()).toBe(true);
  await rendre();
  await expect.poll(enPause).toBe(false);
  await expect(pause).toBeVisible();
});

test("« Pause » pendant la recherche de la durée : le son ne part pas (#1590)", async ({ page, depart }) => {
  const { rendre } = await finsDeDeplacement(page, true);
  await page.addInitScript(() => Object.defineProperty(HTMLMediaElement.prototype, "duration", { get: () => Infinity }));
  await ouvrirDemo(page, depart);
  const son = { nom: "note-vocale.wav", type: "audio/wav", base64: silence(60) };
  const lecteur = await ouvrirLecteur(page, son, "Écouter", "Son");
  // La lecture demandée à l'ouverture attend la durée : le bouton dit déjà « Pause ».
  await lecteur.getByRole("button", { name: "Pause" }).click();
  await rendre();
  await page.waitForTimeout(1_000);
  await expect(lecteur.getByRole("button", { name: "Lire" })).toBeVisible();
  expect(await lecteur.locator("audio").evaluate((el: HTMLAudioElement) => el.paused)).toBe(true);
});

test("une vidéo se regarde dans la conversation, avec les mêmes commandes (#1484)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const lecteur = await regarder(page);
  await expect(lecteur.getByRole("button", { name: "Pause" })).toBeFocused();
  await expect(lecteur).toContainText("/ 0:30");
  const image = lecteur.locator("video");
  await expect(image).not.toHaveAttribute("controls");
  // Un clic sur l'image arrête, puis relance.
  await image.click();
  await expect(lecteur.getByRole("button", { name: "Lire" })).toBeVisible();
  await image.click();
  await expect(lecteur.getByRole("button", { name: "Pause" })).toBeVisible();
  await lecteur.getByRole("slider").press("End");
  await expect(lecteur.getByRole("slider")).toHaveAttribute("aria-valuetext", "30 secondes sur 30 secondes");
});

test("plein écran d'une vidéo : nos commandes y restent, et on en sort (#1484)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const lecteur = await regarder(page);
  const avant = (await lecteur.locator("video").boundingBox())!;
  const bouton = lecteur.getByRole("button", { name: "Plein écran", exact: true });
  await bouton.focus();
  await page.keyboard.press("Enter");
  const quitter = lecteur.getByRole("button", { name: "Quitter le plein écran" });
  await expect(quitter).toBeFocused();
  await expect(quitter).toBeInViewport({ ratio: 1 });
  await expect(lecteur.getByRole("slider")).toBeInViewport({ ratio: 1 });
  await expect.poll(async () => (await lecteur.locator("video").boundingBox())!.width).toBeGreaterThan(avant.width);
  await page.keyboard.press("Enter");
  await expect(bouton).toBeFocused();
  await expect.poll(async () => (await lecteur.locator("video").boundingBox())!.width).toBeCloseTo(avant.width, 0);
});

test("vitesse : le bouton passe à 1,5× puis 2×, et le son suivant garde ce choix (#1572)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const lecteur = await ecouter(page, 80);
  const son = lecteur.locator("audio");
  /** Secondes de son lues par seconde écoulée. */
  const vitesse = () =>
    son.evaluate(async (el: HTMLAudioElement) => {
      const [temps, position] = [performance.now(), el.currentTime];
      await new Promise((fini) => setTimeout(fini, 2000));
      return ((el.currentTime - position) * 1000) / (performance.now() - temps);
    });
  const bouton = lecteur.getByRole("button", { name: /^Vitesse de lecture/ });
  await expect(bouton).toHaveAccessibleName(/^Vitesse de lecture\s: 1×$/);
  await bouton.focus();
  await page.keyboard.press("Enter");
  await expect(bouton).toHaveAccessibleName(/1,5×$/);
  await expect(page.getByText(/^Vitesse de lecture\s: 1,5×$/)).toBeAttached();
  await page.keyboard.press("Enter");
  await expect(bouton).toHaveText("2×");
  await expect(bouton).toBeFocused();
  await expect(son).toHaveJSProperty("preservesPitch", true);
  await expect.poll(vitesse, { timeout: 15_000 }).toBeGreaterThan(1.7);
  await lecteur.getByRole("button", { name: "Pause" }).click();

  const suivant = await lire(page, { nom: "suite.wav", type: "audio/wav", base64: silence(60) }, "Écouter", "Son");
  await expect(suivant.locator("audio")).toHaveJSProperty("playbackRate", 2);
  const autre = suivant.getByRole("button", { name: /^Vitesse de lecture/ });
  await expect(autre).toHaveText("2×");
  await autre.click();
  await expect(autre).toHaveText("1×");
});
