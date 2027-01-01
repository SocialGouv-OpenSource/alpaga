// Rapports d'erreur (#1695), au bureau et au téléphone. La démo ouverte avec `?rapports` se dit
// construite avec une adresse de serveur : rien ne part sans accord ; avec `?rapports=actifs`,
// ils partent sauf refus. Le filtre et l'envoi sont essayés dans `rapports_tests.rs`.
import type { Page } from "@playwright/test";
import { ciblesPetites, contrastesFaibles, coupe, expect, ouvrirDemo, quiALeFocus, test } from "../outils";

const avec = (depart: string, quoi: string) => `${depart}${depart.includes("?") ? "&" : "?"}${quoi}`;
const information = (page: Page) => page.locator(".reports-notice");
const fenetre = (page: Page) => page.getByRole("dialog", { name: "Rapports d’erreur" });
const envoyer = (page: Page) => fenetre(page).getByRole("checkbox", { name: "Envoyer les rapports d’erreur" });

/** Le menu du compte au bureau, l'onglet « Compte » au téléphone ; rend l'entrée « Rapports d'erreur ». */
async function entree(page: Page, isMobile: boolean) {
  if (isMobile) {
    await page.getByRole("button", { name: "Compte", exact: true }).tap();
    await expect(page.getByRole("button", { name: "À propos d’Alpaga" })).toBeVisible();
    return page.getByRole("button", { name: "Rapports d’erreur" });
  }
  await page.getByRole("button", { name: "Mon compte", exact: true }).click();
  await expect(page.getByRole("menuitem", { name: "À propos d’Alpaga" })).toBeVisible();
  return page.getByRole("menuitem", { name: "Rapports d’erreur" });
}

test("version sans adresse de serveur : rien ne s'affiche", async ({ page, depart, isMobile }) => {
  await ouvrirDemo(page, depart);
  await expect(await entree(page, isMobile)).toHaveCount(0);
  await expect(information(page)).toHaveCount(0);
});

test("après accord seulement : l'information ne bloque rien, accepter puis couper", async ({ page, depart, isMobile }) => {
  await ouvrirDemo(page, avec(depart, "rapports"));
  // Dans une zone d'annonce, sans prendre le focus ni couvrir la liste des canaux.
  await expect(page.getByRole("status").filter({ hasText: "Rien ne part sans votre accord." })).toBeVisible();
  await expect(page.getByRole("dialog")).toHaveCount(0);

  await information(page).getByRole("button", { name: "Voir et choisir" }).click();
  await expect(envoyer(page)).not.toBeChecked();
  await expect(fenetre(page)).toContainText("Ce qui ne part jamais");
  await fenetre(page).getByText("Voir le dernier rapport envoyé").click();
  await expect(fenetre(page)).toContainText("Aucun rapport envoyé depuis cet appareil.");

  await envoyer(page).focus();
  await page.keyboard.press("Space");
  await expect(envoyer(page)).toBeChecked();
  await expect(envoyer(page)).toBeFocused();
  await page.keyboard.press("Space");
  await expect(envoyer(page)).not.toBeChecked();
  await expect(page.getByRole("status").filter({ hasText: "Ceux qui attendaient sont effacés." })).toHaveCount(1);
  await fenetre(page).getByRole("button", { name: "Terminé" }).click();
  await expect(information(page)).toHaveCount(0);

  // Le réglage reste dans le menu du compte.
  await (await entree(page, isMobile)).click();
  await expect(envoyer(page)).not.toBeChecked();
});

test("après accord seulement : « Non merci » ferme l'information sans perdre le focus", async ({ page, depart, isMobile }) => {
  await ouvrirDemo(page, avec(depart, "rapports"));
  await information(page).getByRole("button", { name: "Non merci" }).click();
  await expect(information(page)).toHaveCount(0);
  if (!isMobile) expect(await quiALeFocus(page)).not.toBe("personne");
  await (await entree(page, isMobile)).click();
  await expect(envoyer(page)).not.toBeChecked();
});

test("un choix qui ne s'enregistre pas se dit, dans l'information et dans la fenêtre", async ({ page, depart }) => {
  await ouvrirDemo(page, avec(depart, "rapports=disque-plein"));
  const refus = /Votre choix n’a pas été enregistré\s: disque plein/;
  await information(page).getByRole("button", { name: "Non merci" }).click();
  // L'information reste, dans sa zone d'annonce : on peut recommencer.
  await expect(page.getByRole("status").filter({ hasText: refus })).toBeVisible();
  await information(page).getByRole("button", { name: "Voir et choisir" }).click();
  await expect(fenetre(page).getByRole("alert")).toHaveCount(0);
  await envoyer(page).click();
  await expect(fenetre(page).getByRole("alert")).toHaveText(refus);
  await expect(envoyer(page)).not.toBeChecked();
});

test("envoyés sauf refus : dit une fois, le dernier rapport tel quel, couper l'efface", async ({ page, depart, isMobile }) => {
  await ouvrirDemo(page, avec(depart, "rapports=actifs"));
  await expect(information(page)).toContainText("il envoie un rapport pour aider");
  await information(page).getByRole("button", { name: "J’ai compris" }).click();
  await expect(information(page)).toHaveCount(0);
  // Au lancement suivant, elle ne revient pas.
  await ouvrirDemo(page, avec(depart, "rapports=actifs"));
  await (await entree(page, isMobile)).click();
  await expect(envoyer(page)).toBeChecked();
  await expect(information(page)).toHaveCount(0);

  await fenetre(page).getByText("Voir le dernier rapport envoyé").click();
  const rapport = fenetre(page).locator("pre");
  await expect(rapport).toContainText('"release":"alpaga@9.9.0"');
  await expect.poll(() => coupe(rapport), "le rapport se lit en entier").toBe(false);

  await envoyer(page).click();
  await expect(envoyer(page)).not.toBeChecked();
  await expect(rapport).toHaveCount(0);
});

for (const theme of ["light", "dark"] as const) {
  test.describe(theme === "light" ? "clair" : "sombre", () => {
    test.use({ colorScheme: theme });

    test("information et fenêtre : textes contrastés, lisibles à 200 %", async ({ page, depart, isMobile }) => {
      await ouvrirDemo(page, avec(depart, "rapports=actifs"));
      await expect(information(page)).toBeVisible();
      expect(await contrastesFaibles(page, ".reports-notice")).toEqual([]);
      if (isMobile) expect(await ciblesPetites(information(page), 44)).toEqual([]);
      await information(page).getByRole("button", { name: "Voir et choisir" }).click();
      await fenetre(page).getByText("Voir le dernier rapport envoyé").click();
      expect(await contrastesFaibles(page, ".dialog-shell")).toEqual([]);
      // Zoom à 200 % : la moitié de la largeur. Rien ne sort de la fenêtre, tout s'atteint.
      if (!isMobile) await page.setViewportSize({ width: 640, height: 400 });
      const deborde = () => fenetre(page).evaluate((e) => e.scrollWidth - e.clientWidth);
      await expect.poll(deborde, "débordement en largeur").toBeLessThanOrEqual(0);
      const fin = fenetre(page).getByRole("button", { name: "Terminé" });
      await fin.scrollIntoViewIfNeeded();
      await expect(fin).toBeInViewport();
    });
  });
}
