// « À propos d'Alpaga » (#185) : l'état de conformité et le lien vers la déclaration
// d'accessibilité publiée par le site, sur le bureau et au téléphone.
import { expect, ouvrirDemo, test } from "../outils";

test("à propos : état de conformité et déclaration d'accessibilité", async ({ page, depart, isMobile }) => {
  await ouvrirDemo(page, depart);
  if (isMobile) {
    await page.getByRole("button", { name: /^Compte/ }).first().tap();
    await page.getByRole("button", { name: "À propos d’Alpaga" }).tap();
  } else {
    await page.getByRole("button", { name: "Mon compte", exact: true }).click();
    await page.getByRole("menuitem", { name: "À propos d’Alpaga" }).click();
  }
  const fenetre = page.getByRole("dialog", { name: "À propos d’Alpaga" });
  await expect(fenetre).toBeVisible();
  await expect(fenetre.getByText(/^Accessibilité\s:\spartiellement conforme\./)).toBeVisible();
  const lien = fenetre.getByRole("link", { name: "Déclaration d’accessibilité (s’ouvre dans le navigateur)" });
  await expect(lien).toHaveAttribute("href", "https://socialgouv-opensource.github.io/alpaga-website/accessibilite/");
});
