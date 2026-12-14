// Brouillons (#317), en mode démo, sur le bureau (Chromium, WebKit) et le téléphone
// (iPhone, Android) : le texte tapé revient après un rechargement de la page, comme
// après la mort du processus de rendu de la WebView ; envoyé, il ne revient plus.
// La démo garde ses brouillons dans l'onglet (sessionStorage), là où l'app les
// confie au moteur.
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

/** Recharge la page, et attend que la démo soit prête. */
async function recharger(page: Page) {
  await page.reload();
  await expect(page.getByRole("log", { name: "Messages qui arrivent" })).toBeAttached();
}

/** Brouillons rangés par la démo, peu après la dernière frappe. */
const ranges = (page: Page) => page.evaluate(() => sessionStorage.getItem("alpaga.demo.drafts") ?? "");

test("brouillon : le texte tapé revient après un rechargement de la page", async ({ page, depart, isMobile }) => {
  await ouvrirDemo(page, depart);
  await saisieDeGeneral(page, isMobile);
  await page.keyboard.type("Brouillon à garder");
  await expect.poll(() => ranges(page)).toContain("Brouillon à garder");

  await recharger(page);
  const { zone, saisie } = await saisieDeGeneral(page, isMobile);
  await expect(saisie).toHaveValue("Brouillon à garder");

  // Envoyé, il quitte la zone de saisie et ne revient plus.
  if (isMobile) await zone.getByRole("button", { name: "Envoyer" }).tap();
  else await page.keyboard.press("Enter");
  await expect(saisie).toHaveValue("");
  await expect(zone.locator(".msg[data-id]").last()).toContainText("Brouillon à garder");
  await expect.poll(() => ranges(page)).not.toContain("Brouillon à garder");
  await recharger(page);
  await expect((await saisieDeGeneral(page, isMobile)).saisie).toHaveValue("");
});
