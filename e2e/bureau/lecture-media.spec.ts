// Son ou vidéo d'un message (#779) : il s'écoute dans la conversation, après l'antivirus,
// sans téléchargement. Rien n'est demandé au moteur avant « Écouter ».
import { expect, ouvrirDemo, test } from "../outils";

test("un son envoyé s'écoute dans la conversation", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const zone = page.getByRole("main");
  // Un vrai fichier WAV d'un quart de seconde de silence, joint par le champ du trombone.
  await zone.locator('input[type="file"]').evaluate((champ: HTMLInputElement) => {
    const frequence = 8000;
    const echantillons = frequence / 4;
    const octets = new DataView(new ArrayBuffer(44 + echantillons));
    const texte = (debut: number, mot: string) =>
      [...mot].forEach((lettre, i) => octets.setUint8(debut + i, lettre.charCodeAt(0)));
    texte(0, "RIFF");
    octets.setUint32(4, 36 + echantillons, true);
    texte(8, "WAVE");
    texte(12, "fmt ");
    octets.setUint32(16, 16, true);
    octets.setUint16(20, 1, true);
    octets.setUint16(22, 1, true);
    octets.setUint32(24, frequence, true);
    octets.setUint32(28, frequence, true);
    octets.setUint16(32, 1, true);
    octets.setUint16(34, 8, true);
    texte(36, "data");
    octets.setUint32(40, echantillons, true);
    for (let i = 0; i < echantillons; i++) octets.setUint8(44 + i, 128);
    const transfert = new DataTransfer();
    transfert.items.add(new File([octets.buffer], "note-vocale.wav", { type: "audio/wav" }));
    champ.files = transfert.files;
    champ.dispatchEvent(new Event("change", { bubbles: true }));
  });
  // Entrée n'envoie que ce qui est déjà joint (#1034) : attendre le fichier dans la zone de saisie.
  await expect(zone.getByRole("button", { name: "Retirer note-vocale.wav" })).toBeVisible();
  await zone.getByRole("textbox", { name: /^Message dans / }).press("Enter");

  const ecouter = zone.getByRole("button", { name: "Écouter note-vocale.wav" });
  await expect(ecouter).toBeVisible();
  await ecouter.click();
  const lecteur = zone.locator('audio[aria-label="Son note-vocale.wav"]');
  await expect(lecteur).toBeVisible();
  await expect(lecteur).toHaveAttribute("src", /^blob:/);
  await expect(ecouter).toHaveCount(0);
  // Sous 420 px, WebKit cache le bouton du son et les sauts de 15 secondes (#1484).
  expect((await lecteur.boundingBox())?.width).toBeGreaterThanOrEqual(420);
  // Le bouton parti, le focus passe au lecteur (RGAA 12.8).
  await expect(lecteur).toBeFocused();
  // Le fichier reste aussi à télécharger.
  await expect(zone.getByRole("button", { name: "Télécharger note-vocale.wav" })).toBeVisible();
});
