// Son des bannières (#993) : sur l'ordinateur, la page le joue, et la bannière du système
// reste muette. Dans « Notifications », sous « Jouer un son » : le volume, le son joué (celui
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

/** Ce qu'on choisit : un vrai WAV (un quart de seconde de silence, à 8 kHz sur 8 bits) suivi
 * de `zeros` octets nuls, ou ce texte. */
type Contenu = { wav: true; zeros?: number } | { texte: string };

/** Choisit un fichier, fabriqué dans la page, dans le champ caché du son. */
async function choisir(son: Locator, nom: string, type: string, contenu: Contenu) {
  await son.locator('input[type="file"]').evaluate(
    (champ: HTMLInputElement, { nom, type, contenu }) => {
      let partie: BlobPart;
      if ("texte" in contenu) {
        partie = contenu.texte;
      } else {
        const echantillons = 2000;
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
  await son.getByRole("button", { name: "Revenir au son d’Alpaga" }).click();
  await expect(son.getByText("le son d’Alpaga")).toBeVisible();
  await expect(son.getByRole("button", { name: "Revenir au son d’Alpaga" })).toHaveCount(0);
  // Le bouton parti, le focus passe à « Choisir un son… » (RGAA 12.8).
  await expect(son.getByRole("button", { name: "Choisir un son…" })).toBeFocused();
  ({ son } = await rouvrir(page));
  await expect(son.getByText("le son d’Alpaga")).toBeVisible();
});

test("un fichier qui n'est pas un son, illisible ou trop gros est refusé", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const { fenetre, son } = await ouvrirNotifications(page);
  await choisir(son, "notes.txt", "text/plain", { texte: "bonjour" });
  await expect(fenetre.getByText("Ce fichier n’est pas un son.")).toBeVisible();
  await choisir(son, "faux.wav", "audio/wav", { texte: "pas un son" });
  await expect(
    fenetre.getByText("Alpaga ne sait pas lire ce fichier\u00a0: choisissez un son en MP3, OGG ou WAV."),
  ).toBeVisible();
  await choisir(son, "long.wav", "audio/wav", { wav: true, zeros: 2 * 1024 * 1024 });
  await expect(fenetre.getByText("Ce fichier dépasse 2\u00a0Mo\u00a0: choisissez un son plus court.")).toBeVisible();
  // Rien n'a remplacé le son d'Alpaga.
  await expect(son.getByText("le son d’Alpaga")).toBeVisible();
});

test("« Écouter » joue le son réglé, à son volume", async ({ page, depart }) => {
  // Chaque lecture est notée : sa source et son volume.
  await page.addInitScript(() => {
    const lectures: { src: string; volume: number }[] = [];
    Object.assign(window, { lectures });
    const play = HTMLMediaElement.prototype.play;
    HTMLMediaElement.prototype.play = function (this: HTMLMediaElement) {
      lectures.push({ src: this.src, volume: this.volume });
      return play.call(this);
    };
  });
  await ouvrirDemo(page, depart);
  const { son } = await ouvrirNotifications(page);
  const lectures = () => page.evaluate(() => (window as unknown as { lectures: { volume: number }[] }).lectures);
  await son.getByRole("slider", { name: "Volume" }).fill("40");
  await son.getByRole("button", { name: "Écouter" }).click();
  await expect.poll(lectures).toEqual([expect.objectContaining({ src: expect.stringMatching(/^blob:/), volume: 0.4 })]);
});

test("son coupé : ses réglages sont inactifs", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const { fenetre, son } = await ouvrirNotifications(page);
  await fenetre.getByRole("checkbox", { name: "Jouer un son" }).uncheck();
  await expect(son.getByRole("slider", { name: "Volume" })).toBeDisabled();
  await expect(son.getByRole("button", { name: "Écouter" })).toBeDisabled();
  await expect(son.getByRole("button", { name: "Choisir un son…" })).toBeDisabled();
});
