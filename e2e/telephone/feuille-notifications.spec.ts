// Feuille « Notifications » d'un canal, au téléphone (#500, lot 1) : ouverte par la rangée
// « Notifications » de la feuille « Options du canal ». Elle prend son titre pour nom, garde
// ses quatre niveaux en boutons radio (#387), dit ce que valent « Par défaut » et la
// sourdine, reste ouverte après un choix et se ferme par « Fermer ». Sa dernière rangée dit
// l'état des notifications du téléphone et mène à leur fenêtre.
// Le refus du serveur n'arrive pas en démo : il est essayé dans `src/mobile/Sheets.test.tsx`.

import type { Locator, Page } from "@playwright/test";
import { contrastesFaibles, expect, focusDans, ouvrirDemo, quiALeFocus, sansNom, test } from "../outils";

const options = (page: Page) => page.getByRole("dialog", { name: "Options du canal" });
const notifications = (page: Page, titre: string) =>
  page.getByRole("dialog", { name: `Notifications de ${titre}`, exact: true });

/** Ouvre une conversation depuis la liste ; rend le bouton de son titre, qui ouvre ses options. */
async function ouvrir(page: Page, rangee: string | RegExp, titre: string): Promise<Locator> {
  await page.getByRole("button", { name: rangee, exact: true }).tap();
  const ecran = page.getByRole("region", { name: titre, exact: true });
  await expect(ecran).toBeVisible();
  return ecran.getByRole("button", { name: new RegExp(`^${titre}`) });
}

/** Du titre de la conversation à la feuille « Notifications ». */
async function ouvrirNotifications(page: Page, entete: Locator, titre: string): Promise<Locator> {
  await entete.tap();
  await options(page)
    .getByRole("button", { name: /^Notifications/ })
    .tap();
  const feuille = notifications(page, titre);
  await expect(feuille).toBeVisible();
  return feuille;
}

test("la feuille prend son titre pour nom, garde quatre boutons radio et dit ce que vaut chaque niveau", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  const entete = await ouvrir(page, "général", "#général");
  const feuille = await ouvrirNotifications(page, entete, "#général");
  await expect(options(page)).toBeHidden();
  await expect(feuille.getByText("Sur tous vos appareils et dans Tchap web")).toBeVisible();
  expect(await sansNom(feuille)).toEqual([]);
  const groupe = feuille.getByRole("radiogroup", { name: "Notifications de #général", exact: true });
  // Le nom d'un niveau, puis sa ligne d'explication quand il en a une.
  await expect(groupe.getByRole("radio")).toHaveCount(4);
  for (const nom of [
    "Par défaut Mentions et mots-clés",
    "Tous les messages",
    "Mentions et mots-clés",
    "Aucune (sourdine) Ni notification ni non-lu",
  ]) {
    await expect(groupe.getByRole("radio", { name: nom, exact: true })).toBeVisible();
  }
  await expect(groupe.getByRole("radio", { checked: true })).toHaveCount(1);
  await expect(groupe.getByRole("radio", { name: /^Par défaut/ })).toBeChecked();
  // Rien n'est annulé ici : le bouton du bas dit « Fermer ».
  await expect(feuille.getByRole("button", { name: "Fermer", exact: true })).toBeVisible();
  await expect(feuille.getByRole("button", { name: "Annuler" })).toHaveCount(0);
});

test("un choix est enregistré, annoncé, et la feuille reste ouverte ; « Fermer » la ferme", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const entete = await ouvrir(page, "général", "#général");
  const feuille = await ouvrirNotifications(page, entete, "#général");
  const etat = feuille.getByRole("status");
  await expect(etat).toHaveText("");

  await feuille.getByRole("radio", { name: "Tous les messages", exact: true }).tap();
  await expect(feuille.getByRole("radio", { name: "Tous les messages", exact: true })).toBeChecked();
  // Pour VoiceOver et TalkBack : à l'écran, la coche suffit.
  await expect(etat).toHaveText("Notifications de #général : tous les messages");
  await expect(feuille).toBeVisible();

  await feuille.getByRole("radio", { name: /^Aucune \(sourdine\)/ }).tap();
  await expect(feuille.getByRole("radio", { name: /^Aucune \(sourdine\)/ })).toBeChecked();
  await expect(etat).toHaveText("Notifications de #général : aucune, en sourdine");
  await expect(feuille.getByRole("radio", { checked: true })).toHaveCount(1);
  await expect(feuille).toBeVisible();

  await feuille.getByRole("button", { name: "Fermer", exact: true }).tap();
  await expect(feuille).toBeHidden();
  // Le choix a tenu : la feuille « Options du canal » le montre, avec son nom des menus.
  await entete.tap();
  await expect(options(page).getByRole("button", { name: /^Notifications/ })).toContainText("Aucune");
});

test("au clavier : le focus entre sur le niveau coché, reste sur le choix, et Échap le rend au titre du canal", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  const entete = await ouvrir(page, "général", "#général");
  await entete.focus();
  await page.keyboard.press("Enter");
  const rangee = options(page).getByRole("button", { name: /^Notifications/ });
  await rangee.focus();
  await page.keyboard.press("Enter");
  const feuille = notifications(page, "#général");
  await expect(feuille).toBeVisible();
  await expect(feuille.getByRole("radio", { name: /^Par défaut/ }), `le focus est sur ${await quiALeFocus(page)}`).toBeFocused();

  const mentions = feuille.getByRole("radio", { name: "Mentions et mots-clés", exact: true });
  await mentions.focus();
  await page.keyboard.press("Enter");
  await expect(mentions).toBeChecked();
  await expect(feuille.getByRole("status")).toHaveText("Notifications de #général : mentions et mots-clés");
  await expect(mentions).toBeFocused();
  expect(await focusDans(feuille)).toBe(true);

  await page.keyboard.press("Escape");
  await expect(feuille).toBeHidden();
  await expect(entete).toBeFocused();
});

test("message direct : « Par défaut » y vaut « Tous les messages »", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const entete = await ouvrir(page, /^Marie Lefèvre/, "Marie Lefèvre");
  const feuille = await ouvrirNotifications(page, entete, "Marie Lefèvre");
  await expect(feuille.getByRole("radio", { name: "Par défaut Tous les messages", exact: true })).toBeChecked();
  await expect(feuille.getByRole("radio", { name: /^Aucune \(sourdine\)/ })).toBeVisible();
  await expect(feuille.getByRole("radio")).toHaveCount(4);
});

test("la dernière rangée dit l'état des notifications du téléphone et ouvre leur fenêtre", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const entete = await ouvrir(page, "général", "#général");
  let feuille = await ouvrirNotifications(page, entete, "#général");
  const telephone = feuille.getByRole("button", { name: /^Notifications de ce téléphone/ });
  await expect(telephone).toHaveAccessibleName("Notifications de ce téléphone Activées");
  await expect(telephone).toHaveAttribute("aria-haspopup", "dialog");

  await telephone.tap();
  await expect(feuille).toBeHidden();
  const fenetre = page.getByRole("dialog", { name: "Notifications", exact: true });
  await expect(fenetre).toBeVisible();
  await fenetre.getByRole("checkbox", { name: /^Me prévenir des messages qui me concernent/ }).uncheck();
  await fenetre.getByRole("button", { name: "Terminé" }).tap();
  await expect(fenetre).toBeHidden();

  // Coupées sur le téléphone : la rangée le dit, par le mot et par la cloche barrée.
  feuille = await ouvrirNotifications(page, entete, "#général");
  await expect(feuille.getByRole("button", { name: /^Notifications de ce téléphone/ })).toHaveAccessibleName(
    "Notifications de ce téléphone Coupées",
  );
});

for (const theme of ["light", "dark"] as const) {
  test(`cibles de 50 px de haut et contrastes, téléphone muet, thème ${theme}`, async ({ page, depart }) => {
    await page.emulateMedia({ colorScheme: theme });
    await ouvrirDemo(page, depart);
    const entete = await ouvrir(page, "général", "#général");
    // Notifications coupées sur le téléphone : la valeur « Coupées » est mesurée aussi.
    let feuille = await ouvrirNotifications(page, entete, "#général");
    await feuille.getByRole("button", { name: /^Notifications de ce téléphone/ }).tap();
    const fenetre = page.getByRole("dialog", { name: "Notifications", exact: true });
    await fenetre.getByRole("checkbox", { name: /^Me prévenir des messages qui me concernent/ }).uncheck();
    await fenetre.getByRole("button", { name: "Terminé" }).tap();
    feuille = await ouvrirNotifications(page, entete, "#général");
    await expect(feuille.getByRole("button", { name: /^Notifications de ce téléphone/ })).toContainText("Coupées");

    // Toute la rangée est la cible : 50 px au moins, sur toute la largeur de la feuille.
    const largeur = (await feuille.boundingBox())?.width ?? 0;
    const rangees = await feuille
      .locator(".m-sheet-item")
      .evaluateAll((liste) => liste.map((b) => ({ nom: (b.textContent ?? "").trim(), ...b.getBoundingClientRect().toJSON() })));
    expect(rangees).toHaveLength(5);
    for (const r of rangees) {
      expect(r.height, r.nom).toBeGreaterThanOrEqual(50);
      expect(r.width, r.nom).toBeGreaterThanOrEqual(largeur - 40);
    }
    expect((await feuille.getByRole("button", { name: "Fermer", exact: true }).boundingBox())?.height).toBeGreaterThanOrEqual(44);
    expect(await contrastesFaibles(page, ".m-sheet")).toEqual([]);
  });
}
