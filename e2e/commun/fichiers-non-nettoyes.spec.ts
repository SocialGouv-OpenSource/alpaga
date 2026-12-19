// Photo ou vidéo que le moteur n'a pas pu nettoyer de sa position (#450) : une seule
// question avant l'envoi, la même fenêtre au bureau et au téléphone. Elle est annoncée
// comme une alerte (alertdialog), nommée par son titre et décrite par son texte, avec
// le nom du fichier. « Ne pas l'envoyer » a le focus, et Échap vaut ce choix : rien ne
// part, le fichier reste joint, et le focus revient à la zone de saisie. Les autres
// fichiers partent sans attendre. Dans la démo, un nom en .dng tient lieu de photo brute.
import type { Locator } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

/** Joint des fichiers par le champ du trombone, comme le choix du système. */
async function joindre(zone: Locator, fichiers: { nom: string; type: string }[]) {
  await zone.locator('input[type="file"]').evaluate((champ: HTMLInputElement, liste) => {
    const transfert = new DataTransfer();
    for (const { nom, type } of liste) transfert.items.add(new File(["octets"], nom, { type }));
    champ.files = transfert.files;
    champ.dispatchEvent(new Event("change", { bubbles: true }));
  }, fichiers);
}

test("photo impossible à nettoyer : une question avant l'envoi, « Ne pas l'envoyer » par défaut (#450)", async ({
  page,
  depart,
  isMobile,
}) => {
  await ouvrirDemo(page, depart);
  if (isMobile) await page.getByRole("button", { name: "général", exact: true }).tap();
  const zone = isMobile ? page.getByRole("region", { name: "#général" }) : page.getByRole("main");
  const fichiers = zone.getByRole("list", { name: "Fichiers joints" });
  const saisie = zone.getByRole("textbox", { name: "Message dans #général" });
  const envoyer = async () => {
    if (isMobile) await zone.getByRole("button", { name: "Envoyer", exact: true }).tap();
    else await saisie.press("Enter");
  };
  const question = page.getByRole("alertdialog", { name: /^Envoyer ce fichier quand même\s\?$/ });

  await joindre(zone, [
    { nom: "releve.pdf", type: "application/pdf" },
    { nom: "photo-brute.dng", type: "image/x-adobe-dng" },
  ]);
  await expect(fichiers.getByRole("listitem")).toHaveCount(2);
  await envoyer();
  await expect(question).toBeVisible();
  await expect(question).toHaveAccessibleDescription(
    /il contient peut-être l’endroit où il a été pris\.[\s\S]*photo-brute\.dng/,
  );
  const refus = question.getByRole("button", { name: "Ne pas l’envoyer" });
  await expect(refus).toBeFocused();
  // Le PDF n'a pas attendu la réponse.
  await expect(zone.locator(".attachment", { hasText: "releve.pdf" })).toBeVisible();

  // Échap au bureau, le bouton au téléphone : rien ne part, le fichier reste joint.
  if (isMobile) await refus.tap();
  else await page.keyboard.press("Escape");
  await expect(question).toHaveCount(0);
  if (!isMobile) await expect(saisie).toBeFocused();
  await expect(fichiers.getByRole("listitem")).toHaveCount(1);
  await expect(fichiers).toContainText("photo-brute.dng");
  await expect(zone.locator(".attachment", { hasText: "photo-brute.dng" })).toHaveCount(0);

  // Avec l'accord de l'agent, il part.
  await envoyer();
  const accord = question.getByRole("button", { name: "Envoyer quand même" });
  if (isMobile) await accord.tap();
  else await accord.click();
  await expect(zone.locator(".attachment", { hasText: "photo-brute.dng" })).toBeVisible();
  await expect(fichiers).toHaveCount(0);
});
