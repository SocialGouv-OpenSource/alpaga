// Son illisible au téléphone (#835) : « Écouter » disparaît, et le focus ne tombe pas dans
// le vide. Sous Android, il va au premier bouton pour garder le fichier ; sur iPhone, sans
// partage avant #469, à la phrase qui dit quoi faire.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

/** Le pont d'Android, simulé : partager et enregistrer dans Téléchargements. */
async function pontAndroid(page: Page) {
  await page.addInitScript(() => {
    Object.assign(window, {
      AlpagaAndroid: {
        insets: () => JSON.stringify({ top: 0, right: 0, bottom: 0, left: 0, ime: false }),
        systemBars: () => undefined,
        share: () => true,
        canSaveToDownloads: () => true,
        saveToDownloads: () => undefined,
      },
    });
  });
}

/** Envoie dans #général un « son » que personne ne sait lire : du texte, sous un type audio. */
async function envoyerSonIllisible(page: Page, depart: string) {
  await ouvrirDemo(page, depart);
  await page.getByRole("button", { name: "général", exact: true }).tap();
  const canal = page.getByRole("region", { name: "#général" });
  await canal.locator('input[type="file"]').evaluate((champ: HTMLInputElement) => {
    const transfert = new DataTransfer();
    transfert.items.add(new File(["pas un son"], "inconnu.wav", { type: "audio/wav" }));
    champ.files = transfert.files;
    champ.dispatchEvent(new Event("change", { bubbles: true }));
  });
  await canal.getByRole("button", { name: "Envoyer", exact: true }).tap();
  const ecouter = canal.getByRole("button", { name: "Écouter inconnu.wav" });
  await ecouter.tap();
  await expect(ecouter).toHaveCount(0);
  return canal;
}

test("Android : le focus va à « Enregistrer dans Téléchargements »", async ({ page, depart, browserName }) => {
  test.skip(browserName !== "chromium", "pont d'Android, simulé dans Chromium");
  await pontAndroid(page);
  const canal = await envoyerSonIllisible(page, depart);
  await expect(canal.getByText("Format illisible sur ce téléphone : enregistrez ou partagez le fichier")).toBeVisible();
  await expect(canal.getByRole("button", { name: "Enregistrer inconnu.wav dans Téléchargements" })).toBeFocused();
});

test("iPhone : le focus va à la phrase qui dit quoi faire (#469)", async ({ page, depart, browserName }) => {
  test.skip(browserName !== "webkit", "iPhone");
  const canal = await envoyerSonIllisible(page, depart);
  const phrase = canal.getByText("Format illisible sur ce téléphone : ouvrez le fichier depuis un ordinateur");
  await expect(phrase).toBeFocused();
});
