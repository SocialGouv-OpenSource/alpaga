// « Me le rappeler » au téléphone (#699), en mode démo : l'action dans la feuille d'un
// message, la même fenêtre des heures qu'au bureau (#661), puis « Rappels » dans l'onglet
// Compte, qui ouvre le panneau en couche, avec de quoi annuler le rappel.
import { expect, ouvrirDemo, test } from "../outils";

test("programmer un rappel depuis la feuille d'un message, le voir dans Compte, l'annuler (#699)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await page
    .getByRole("region", { name: "Canaux" })
    .getByRole("button", { name: /^général(,|$)/ })
    .tap();
  const canal = page.getByRole("region", { name: "#général" });
  const message = canal.locator(".msg[data-id]").filter({ hasText: "tu nous fais le point" }).first();
  await message.getByRole("button", { name: "Plus d’actions" }).focus();
  await page.keyboard.press("Enter");
  const feuille = page.getByRole("dialog", { name: "Actions du message" });
  await feuille.getByRole("button", { name: "Me le rappeler…" }).tap();
  await expect(feuille).toBeHidden();

  const fenetre = page.getByRole("dialog", { name: "Me le rappeler" });
  // À 375 px, la fenêtre tient dans l'écran, « Programmer » compris.
  const programmer = fenetre.getByRole("button", { name: "Programmer" });
  await expect(programmer).toBeInViewport({ ratio: 1 });
  await fenetre.getByRole("button", { name: "Dans 1 heure" }).tap();
  await expect(fenetre).toBeHidden();

  await canal.getByRole("button", { name: "Retour aux canaux" }).tap();
  await page.getByRole("navigation", { name: "Sections" }).getByRole("button", { name: /^Compte/ }).tap();
  await page.getByRole("region", { name: "Compte" }).getByRole("button", { name: "Rappels (1)" }).tap();

  const panneau = page.getByRole("complementary", { name: "Rappels" });
  await expect(panneau).toContainText("Sur ce téléphone");
  const rappel = panneau.getByRole("listitem");
  await expect(rappel).toHaveCount(1);
  await expect(rappel).toContainText(/Rappel (demain )?à \d\d:\d\d/);
  await rappel.getByRole("button", { name: /^Annuler le rappel/ }).tap();
  await expect(panneau.getByRole("listitem")).toHaveCount(0);
  await expect(panneau).toContainText("Appuyez longuement sur un message");
});

test("« Rappels » : toucher un rappel referme la vue et montre son message (#1538)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await page
    .getByRole("region", { name: "Canaux" })
    .getByRole("button", { name: /^général(,|$)/ })
    .tap();
  const canal = page.getByRole("region", { name: "#général" });
  const message = canal.locator(".msg[data-id]").filter({ hasText: "tu nous fais le point" }).first();
  await message.getByRole("button", { name: "Plus d’actions" }).focus();
  await page.keyboard.press("Enter");
  const feuille = page.getByRole("dialog", { name: "Actions du message" });
  await feuille.getByRole("button", { name: "Me le rappeler…" }).tap();
  const fenetre = page.getByRole("dialog", { name: "Me le rappeler" });
  await fenetre.getByRole("button", { name: "Dans 1 heure" }).tap();
  await expect(fenetre).toBeHidden();

  await canal.getByRole("button", { name: "Retour aux canaux" }).tap();
  await page.getByRole("navigation", { name: "Sections" }).getByRole("button", { name: /^Compte/ }).tap();
  await page.getByRole("region", { name: "Compte" }).getByRole("button", { name: "Rappels (1)" }).tap();
  const panneau = page.getByRole("complementary", { name: "Rappels" });

  // Toucher le rappel : la vue s'efface, et le canal paraît, le message en vue.
  await panneau.getByRole("button", { name: /tu nous fais le point/ }).tap();
  await expect(panneau).toBeHidden();
  await expect(canal).toBeVisible();
  await expect(message).toBeInViewport();
});
