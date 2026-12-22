// Son des bannières (#993) : sous Linux, la page le joue (la démo montre ces réglages comme
// sous Linux). Dans « Notifications », sous « Jouer un son » : le volume, le son joué (celui
// d'Alpaga, ou un fichier de l'ordinateur, vérifié avant d'être retenu), « Écouter » et le
// retour au son d'Alpaga. Les choix sont enregistrés aussitôt.
import type { Locator, Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

async function ouvrirNotifications(page: Page) {
  await page.getByRole("button", { name: "Mon compte", exact: true }).click();
  await page.getByRole("menuitem", { name: "Notifications", exact: true }).click();
  const fenetre = page.getByRole("dialog", { name: "Notifications" });
  await expect(fenetre).toBeVisible();
  return { fenetre, son: fenetre.getByRole("group", { name: "Son des notifications" }) };
}

async function rouvrir(page: Page) {
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog", { name: "Notifications" })).toBeHidden();
  return ouvrirNotifications(page);
}

/** Ce qu'on choisit : un vrai WAV de silence, à 8 kHz sur 8 bits, de `secondes` (un quart de
 * seconde par défaut) et suivi de `zeros` octets nuls, ou ce texte. */
type Contenu = { wav: true; secondes?: number; zeros?: number } | { texte: string };

/** Choisit un fichier, fabriqué dans la page, dans le champ caché du son. */
async function choisir(son: Locator, nom: string, type: string, contenu: Contenu) {
  await son.locator('input[type="file"]').evaluate(
    (champ: HTMLInputElement, { nom, type, contenu }) => {
      let partie: BlobPart;
      if ("texte" in contenu) {
        partie = contenu.texte;
      } else {
        const echantillons = Math.round(8000 * (contenu.secondes ?? 0.25));
        const octets = new DataView(new ArrayBuffer(44 + echantillons + (contenu.zeros ?? 0)));
        const texte = (debut: number, mot: string) =>
          [...mot].forEach((lettre, i) => octets.setUint8(debut + i, lettre.charCodeAt(0)));
        texte(0, "RIFF");
        octets.setUint32(4, 36 + echantillons, true);
        texte(8, "WAVEfmt ");
        octets.setUint32(16, 16, true);
        octets.setUint16(20, 1, true);
        octets.setUint16(22, 1, true);
        octets.setUint32(24, 8000, true);
        octets.setUint32(28, 8000, true);
        octets.setUint16(32, 1, true);
        octets.setUint16(34, 8, true);
        texte(36, "data");
        octets.setUint32(40, echantillons, true);
        for (let i = 0; i < echantillons; i++) octets.setUint8(44 + i, 128);
        partie = octets.buffer;
      }
      const transfert = new DataTransfer();
      transfert.items.add(new File([partie], nom, { type }));
      champ.files = transfert.files;
      champ.dispatchEvent(new Event("change", { bubbles: true }));
    },
    { nom, type, contenu },
  );
}

/** Note chaque lecture : sa source, son volume, le type et la taille du son, et l'élément. */
async function noterLesLectures(page: Page) {
  await page.addInitScript(() => {
    const lectures: { src: string; volume: number; type?: string; taille?: number; issue?: string }[] = [];
    const lecteurs: HTMLMediaElement[] = [];
    Object.assign(window, { lectures, lecteurs });
    const play = HTMLMediaElement.prototype.play;
    HTMLMediaElement.prototype.play = function (this: HTMLMediaElement) {
      const lecture: (typeof lectures)[number] = { src: this.src, volume: this.volume };
      lectures.push(lecture);
      lecteurs.push(this);
      void fetch(this.src)
        .then((r) => r.blob())
        .then((son) => Object.assign(lecture, { type: son.type, taille: son.size }));
      const lancee = play.call(this);
      lancee.then(
        () => (lecture.issue = "jouée"),
        () => (lecture.issue = "interrompue"),
      );
      return lancee;
    };
  });
}

type Lecture = { src: string; volume: number; type?: string; taille?: number; issue?: string };
const lectures = (page: Page) => page.evaluate(() => (window as unknown as { lectures: Lecture[] }).lectures);

test("le volume du son des notifications est retenu", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  let { son } = await ouvrirNotifications(page);
  const volume = son.getByRole("slider", { name: "Volume" });
  await expect(volume).toHaveValue("80");
  await volume.fill("40");
  await expect(son.getByText("40\u00a0%")).toBeVisible();
  ({ son } = await rouvrir(page));
  await expect(son.getByRole("slider", { name: "Volume" })).toHaveValue("40");
});

test("un son choisi remplace celui d'Alpaga, jusqu'au retour", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  let { son } = await ouvrirNotifications(page);
  await expect(son.getByText("le son d’Alpaga")).toBeVisible();
  await expect(son.getByRole("button", { name: "Revenir au son d’Alpaga" })).toHaveCount(0);
  const bouton = son.getByRole("button", { name: "Choisir un son…" });
  await bouton.focus();
  await choisir(son, "cloche.wav", "audio/wav", { wav: true });
  await expect(son.getByText("cloche.wav")).toBeVisible();
  // Le focus reste sur le bouton qui a ouvert le choix (RGAA 12.8).
  await expect(bouton).toBeFocused();
  await expect(page.getByText("Son des notifications\u00a0: cloche.wav.")).toBeAttached();
  // Fermée puis rouverte : le son choisi est retenu.
  ({ son } = await rouvrir(page));
  await expect(son.getByText("cloche.wav")).toBeVisible();
  // Au clavier : sur Mac, un clic ne donne pas le focus à un bouton, il n'y aurait rien à rendre.
  await son.getByRole("button", { name: "Revenir au son d’Alpaga" }).focus();
  await page.keyboard.press("Enter");
  await expect(son.getByText("le son d’Alpaga")).toBeVisible();
  await expect(son.getByRole("button", { name: "Revenir au son d’Alpaga" })).toHaveCount(0);
  // Le bouton parti, le focus passe à « Choisir un son… » (RGAA 12.8).
  await expect(son.getByRole("button", { name: "Choisir un son…" })).toBeFocused();
  ({ son } = await rouvrir(page));
  await expect(son.getByText("le son d’Alpaga")).toBeVisible();
});

test("un fichier vide, qui n'est pas un son, illisible, trop gros ou trop long est refusé", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const { son } = await ouvrirNotifications(page);
  const refus = son.getByRole("alert");
  // L'erreur s'affiche sous les boutons du son, là où l'on vient d'agir, et elle est annoncée.
  const refuse = async (nom: string, type: string, contenu: Contenu, message: string) => {
    await choisir(son, nom, type, contenu);
    await expect(refus).toHaveText(message);
    await expect(refus).toBeInViewport();
  };
  await refuse("notes.txt", "text/plain", { texte: "bonjour" }, "Ce fichier n’est pas un son.");
  await refuse("vide.wav", "audio/wav", { texte: "" }, "Ce fichier est vide.");
  await refuse(
    "faux.wav",
    "audio/wav",
    { texte: "pas un son" },
    "Alpaga ne sait pas lire ce fichier\u00a0: choisissez un son en MP3, OGG ou WAV.",
  );
  await refuse(
    "long.wav",
    "audio/wav",
    { wav: true, zeros: 2 * 1024 * 1024 },
    "Ce fichier dépasse 2\u00a0Mo\u00a0: choisissez un son plus court.",
  );
  await refuse(
    "chanson.wav",
    "audio/wav",
    { wav: true, secondes: 11 },
    "Ce son dure plus de 10\u00a0s\u00a0: choisissez un son plus court.",
  );
  // Rien n'a remplacé le son d'Alpaga.
  await expect(son.getByText("le son d’Alpaga")).toBeVisible();
});

test("un nom de son est nettoyé et ne déborde pas de la fenêtre", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const { fenetre, son } = await ouvrirNotifications(page);
  await choisir(son, `${"a".repeat(140)}\u202e.wav`, "audio/wav", { wav: true });
  const nom = son.locator("strong");
  await expect(nom).toHaveText(`${"a".repeat(99)}…`);
  const corps = fenetre.locator(".dialog-body");
  expect(await corps.evaluate((e) => e.scrollWidth - e.clientWidth)).toBeLessThanOrEqual(0);
});

test("« Écouter » joue le son réglé, à son volume, un à la fois", async ({ page, depart }) => {
  await noterLesLectures(page);
  await ouvrirDemo(page, depart);
  const { son } = await ouvrirNotifications(page);
  const ecouter = son.getByRole("button", { name: "Écouter" });
  await son.getByRole("slider", { name: "Volume" }).fill("40");
  await ecouter.click();
  await expect
    .poll(() => lectures(page))
    .toEqual([expect.objectContaining({ src: expect.stringMatching(/^blob:/), volume: 0.4, type: "audio/wav" })]);
  // Un son choisi : c'est lui qu'« Écouter » joue.
  await choisir(son, "cloche.wav", "audio/wav", { wav: true, secondes: 3 });
  await expect(son.getByText("cloche.wav")).toBeVisible();
  await ecouter.click();
  await expect.poll(async () => (await lectures(page))[1]).toMatchObject({ type: "audio/wav", taille: 44 + 24_000 });
  // Un autre son du même type : le nouveau est joué, pas l'ancien gardé en mémoire.
  await choisir(son, "gong.wav", "audio/wav", { wav: true, secondes: 2 });
  await expect(son.getByText("gong.wav")).toBeVisible();
  await ecouter.click();
  await expect.poll(async () => (await lectures(page))[2]).toMatchObject({ taille: 44 + 16_000 });
  // La lecture précédente s'arrête : deux sons ne se superposent pas.
  const enCours = () =>
    page.evaluate(() => (window as unknown as { lecteurs: HTMLMediaElement[] }).lecteurs.map((l) => !l.paused));
  await ecouter.click();
  await expect.poll(enCours).toEqual([false, false, false, true]);
  // Deux clics dans la même tâche : la première lecture est arrêtée par la seconde avant d'avoir
  // commencé, quelle que soit la charge de la machine. Ce n'est pas une erreur, rien n'est annoncé.
  await ecouter.evaluate((bouton: HTMLButtonElement) => {
    bouton.click();
    bouton.click();
  });
  await expect.poll(async () => (await lectures(page)).length).toBe(6);
  await expect.poll(async () => (await lectures(page)).slice(4).map((l) => l.issue)).toEqual(["interrompue", "jouée"]);
  await page.evaluate(() => new Promise((fini) => requestAnimationFrame(() => requestAnimationFrame(fini))));
  await expect(son.getByRole("alert")).toHaveCount(0);
});

test("son coupé : ses réglages sont inactifs", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const { fenetre, son } = await ouvrirNotifications(page);
  await choisir(son, "cloche.wav", "audio/wav", { wav: true });
  await expect(son.getByText("cloche.wav")).toBeVisible();
  await fenetre.getByRole("checkbox", { name: "Jouer un son" }).uncheck();
  await expect(son.getByRole("slider", { name: "Volume" })).toBeDisabled();
  await expect(son.getByRole("button", { name: "Écouter" })).toBeDisabled();
  await expect(son.getByRole("button", { name: "Choisir un son…" })).toBeDisabled();
  await expect(son.getByRole("button", { name: "Revenir au son d’Alpaga" })).toBeDisabled();
});

test("un son choisi dont le fichier a disparu : « Écouter » le dit, et la fenêtre revient au son d'Alpaga", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, `${depart}${depart.includes("?") ? "&" : "?"}son-disparu`);
  const { son } = await ouvrirNotifications(page);
  await choisir(son, "cloche.wav", "audio/wav", { wav: true });
  await expect(son.getByText("cloche.wav")).toBeVisible();
  const ecouter = son.getByRole("button", { name: "Écouter" });
  // Le son se joue une fois, puis son fichier disparaît de l'ordinateur.
  await ecouter.click();
  await expect(son.getByRole("alert")).toHaveCount(0);
  // « Écouter » le relit dans le moteur : la page ne rejoue pas l'ancien son gardé en mémoire.
  await ecouter.click();
  await expect(son.getByRole("alert")).toHaveText(
    "Le son ne se joue pas. Le son choisi n’est plus là\u00a0: les notifications joueront le son d’Alpaga.",
  );
  // La fenêtre montre le son qui sera joué, sans attendre d'être rouverte.
  await expect(son.locator("strong")).toHaveText("le son d’Alpaga");
  await expect(son.getByRole("button", { name: "Revenir au son d’Alpaga" })).toHaveCount(0);
});

test("un son choisi dont le fichier a disparu : la fenêtre rouverte montre le son d'Alpaga", async ({ page, depart }) => {
  await noterLesLectures(page);
  await ouvrirDemo(page, `${depart}${depart.includes("?") ? "&" : "?"}son-disparu`);
  let { son } = await ouvrirNotifications(page);
  await choisir(son, "cloche.wav", "audio/wav", { wav: true });
  await expect(son.locator("strong")).toHaveText("cloche.wav");
  await son.getByRole("button", { name: "Écouter" }).click();
  // Le son a été lu une fois : son fichier disparaît ensuite.
  await expect.poll(async () => (await lectures(page)).length).toBe(1);
  ({ son } = await rouvrir(page));
  await expect(son.locator("strong")).toHaveText("le son d’Alpaga");
});
