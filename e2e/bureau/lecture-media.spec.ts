// Son d'un message (#779) : il s'écoute dans la conversation, après l'antivirus, sans
// téléchargement, avec nos propres commandes (#1484). Rien n'est demandé au moteur avant « Écouter ».
import type { Page } from "@playwright/test";
import { contrastesFaibles, expect, focusAuClavier, joindre, ouvrirDemo, silence, test } from "../outils";

/** Envoie un son de `secondes` dans le canal ouvert, clique sur « Écouter », et rend le lecteur. */
async function ecouter(page: Page, secondes: number, dureeConnue = true) {
  const zone = page.getByRole("main");
  await joindre(zone.locator('input[type="file"]'), [
    { nom: "note-vocale.wav", type: "audio/wav", base64: silence(secondes) },
  ]);
  // Entrée n'envoie que ce qui est déjà joint (#1034) : attendre le fichier dans la zone de saisie.
  await expect(zone.getByRole("button", { name: "Retirer note-vocale.wav" })).toBeVisible();
  await zone.getByRole("textbox", { name: /^Message dans / }).press("Enter");
  const bouton = zone.getByRole("button", { name: "Écouter note-vocale.wav" });
  await bouton.click();
  await expect(bouton).toHaveCount(0);
  const lecteur = zone.getByRole("group", { name: "Son note-vocale.wav" });
  // Prêt : la durée est connue, et la lecture a commencé d'elle-même.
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
    const temps = () => lecteur.locator("audio").evaluate((el: HTMLAudioElement) => el.currentTime);
    await expect.poll(temps).toBeGreaterThan(1);
    expect(await temps()).toBeLessThan(20);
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
});

test("« Pause » pendant que la lecture attend la fin d'un déplacement : le son ne repart pas (#1590)", async ({ page, depart }) => {
  // Retient les fins de déplacement (`seeked`) quand l'essai le demande, puis les rend.
  await page.addInitScript(() => {
    const w = Object.assign(window, { retenir: false, retenus: [] as EventTarget[] });
    document.addEventListener(
      "seeked",
      (e) => {
        if (!w.retenir || !e.target) return;
        e.stopImmediatePropagation();
        w.retenus.push(e.target);
      },
      true,
    );
  });
  const retenir = () => page.evaluate(() => void Object.assign(window, { retenir: true }));
  const rendre = async () => {
    await page.waitForFunction(() => (window as unknown as { retenus: EventTarget[] }).retenus.length > 0);
    await page.evaluate(() => {
      const w = window as unknown as { retenir: boolean; retenus: EventTarget[] };
      w.retenir = false;
      w.retenus.splice(0).forEach((son) => son.dispatchEvent(new Event("seeked")));
    });
  };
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
