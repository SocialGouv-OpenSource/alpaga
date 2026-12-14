// Raccourcis d'emoji (#258), en mode démo, sur le bureau (Chromium, WebKit) et le téléphone
// (iPhone, Android) : « :) » devient 🙂 à la frappe, Retour arrière rend le texte tapé, et
// le réglage d'Apparence les désactive.
import type { Locator, Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const toucher = (cible: Locator, mobile: boolean) => (mobile ? cible.tap() : cible.click());

/** Ouvre #général et met le focus dans sa zone de saisie. */
async function saisieDeGeneral(page: Page, mobile: boolean) {
  await toucher(page.getByRole("button", { name: /^général(,|$)/ }), mobile);
  const zone = mobile ? page.getByRole("region", { name: "#général" }) : page.getByRole("main", { name: "#général" });
  const saisie = zone.getByRole("textbox", { name: "Message dans #général" });
  await toucher(saisie, mobile);
  return { zone, saisie };
}

test("raccourcis : « :) » devient 🙂 à la frappe, et Retour arrière rend le texte tapé", async ({ page, depart, isMobile }) => {
  await ouvrirDemo(page, depart);
  const { zone, saisie } = await saisieDeGeneral(page, isMobile);
  await page.keyboard.type("Bonjour :) ");
  await expect(saisie).toHaveValue("Bonjour 🙂 ");
  await page.keyboard.press("Backspace");
  await expect(saisie).toHaveValue("Bonjour :) ");
  // Ni au milieu d'un mot, ni dans du code.
  await page.keyboard.type("a:) `b :) ` ");
  await expect(saisie).toHaveValue("Bonjour :) a:) `b :) ` ");
  // Le raccourci qui finit le message devient son emoji à l'envoi ; celui rendu par
  // Retour arrière reste tel quel.
  await page.keyboard.type("à demain ;)");
  if (isMobile) await zone.getByRole("button", { name: "Envoyer" }).tap();
  else await page.keyboard.press("Enter");
  await expect(saisie).toHaveValue("");
  const message = zone.locator(".msg[data-id]").last();
  await expect(message).toContainText("Bonjour :) a:)");
  await expect(message).toContainText("à demain 😉");
});

test("raccourcis : le réglage d'Apparence les désactive, et l'appareil s'en souvient", async ({ page, depart, isMobile }) => {
  await ouvrirDemo(page, depart);
  if (isMobile) {
    await page.getByRole("navigation", { name: "Sections" }).getByRole("button", { name: /^Compte/ }).tap();
    await page.getByRole("button", { name: "Apparence", exact: true }).tap();
  } else {
    await page.getByRole("button", { name: "Mon compte", exact: true }).click();
    await page.getByRole("menuitem", { name: "Apparence" }).click();
  }
  const fenetre = page.getByRole("dialog", { name: "Apparence" });
  const reglage = fenetre.getByRole("checkbox", { name: /^Transformer les émoticônes en emoji/ });
  await expect(reglage).toBeChecked();
  await toucher(reglage, isMobile);
  await expect(reglage).not.toBeChecked();
  await toucher(fenetre.getByRole("button", { name: "Terminé" }), isMobile);
  await expect(fenetre).toBeHidden();

  await ouvrirDemo(page, depart);
  const { saisie } = await saisieDeGeneral(page, isMobile);
  await page.keyboard.type("Bonjour :) ");
  await expect(saisie).toHaveValue("Bonjour :) ");
});
