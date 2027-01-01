// Un lien vers un message (#1814), en mode démo, au bureau et au téléphone : sa carte sous le lien,
// et le clic qui mène au message. Ce qu'elle tait est dans `LinkedMessages.test.tsx`.
import type { Locator, Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const toucher = (cible: Locator, mobile: boolean) => (mobile ? cible.tap() : cible.click());
const conversation = (page: Page, mobile: boolean, nom: RegExp) =>
  mobile ? page.getByRole("region", { name: nom }) : page.getByRole("main", { name: nom });

test("la carte montre le message visé et y mène ; pas de carte d'un canal inconnu (#1814)", async ({ page, depart, isMobile }) => {
  await ouvrirDemo(page, depart);
  const liste = page.getByRole(isMobile ? "region" : "navigation", { name: "Canaux" });
  await toucher(liste.getByRole("button", { name: /^support-utilisateurs/ }), isMobile);
  const support = conversation(page, isMobile, /support-utilisateurs/);
  await support.getByRole("textbox", { name: /^Message dans/ }).fill("À lire : https://matrix.to/#/%23general:demo/$g2 et https://matrix.to/#/%23ailleurs:demo/$g2");
  await toucher(support.getByRole("button", { name: "Envoyer", exact: true }), isMobile);

  const carte = support.getByRole("button", { name: /^Aller au message de / });
  await expect(carte).toHaveCount(1);
  await expect(carte).toContainText("Karim Benali");
  await expect(carte).toContainText("#général");
  await expect(carte).toContainText("bascule Tchap au séminaire");
  await toucher(carte, isMobile);
  await expect(conversation(page, isMobile, /général/).locator('[data-id="$g2"], [data-id="g2"]').first()).toBeVisible();
});
