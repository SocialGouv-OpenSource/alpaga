// Fichier trop volumineux ou refusé à l'envoi (#452, RGAA 7.5) : sa carte le dit, et la
// région status l'annonce aussi, au bureau comme au téléphone. Sans elle, un agent
// aveugle croyait son fichier parti. Dans la démo, la limite est de 20 Mio, et un nom
// qui commence par « eicar » est refusé par le serveur.
import type { Locator } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

/** Joint des fichiers par le champ du trombone, comme le choix du système. */
async function joindre(zone: Locator, fichiers: { nom: string; type: string; taille: number }[]) {
  await zone.locator('input[type="file"]').evaluate((champ: HTMLInputElement, liste) => {
    const transfert = new DataTransfer();
    for (const { nom, type, taille } of liste) transfert.items.add(new File([new Uint8Array(taille)], nom, { type }));
    champ.files = transfert.files;
    champ.dispatchEvent(new Event("change", { bubbles: true }));
  }, fichiers);
}

test("fichier refusé : annoncé dans la région status, au bureau et au téléphone (#452)", async ({
  page,
  depart,
  isMobile,
}) => {
  await ouvrirDemo(page, depart);
  if (isMobile) await page.getByRole("button", { name: "général", exact: true }).tap();
  const zone = isMobile ? page.getByRole("region", { name: "#général" }) : page.getByRole("main");
  const fichiers = zone.getByRole("list", { name: "Fichiers joints" });
  const annonce = page.locator(".live-region[role='status']");

  // Trop volumineux : la carte le dit, l'annonce aussi.
  await joindre(zone, [{ nom: "reunion.mp4", type: "video/mp4", taille: 21 * 1024 * 1024 }]);
  await expect(fichiers.getByRole("listitem").first()).toContainText("Trop volumineux : 21 Mio");
  await expect(annonce).toHaveText("reunion.mp4 : trop volumineux, 20 Mio au plus");

  // Refusé par le serveur : la carte reste, en rouge, et l'annonce le dit.
  await joindre(zone, [{ nom: "eicar.com", type: "application/octet-stream", taille: 68 }]);
  await expect(fichiers.getByRole("listitem")).toHaveCount(2);
  if (isMobile) await zone.getByRole("button", { name: "Envoyer", exact: true }).tap();
  else await zone.getByRole("textbox", { name: "Message dans #général" }).press("Enter");
  await expect(annonce).toHaveText("eicar.com n’a pas pu être envoyé");
  await expect(fichiers.getByRole("listitem").last()).toContainText("Refusé à l’envoi");
});
