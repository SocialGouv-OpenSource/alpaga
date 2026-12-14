// Réagir avec n'importe quel emoji (#299), en mode démo. Sur le bureau : trois réactions
// rapides et « Réagir » dans la barre d'actions, « Ajouter une réaction » au bout des
// réactions. Au téléphone : « Plus de réactions » dans la feuille d'actions. Les réactions
// rapides sont les emojis récents d'abord.
import type { Locator, Page } from "@playwright/test";
import { contrastesFaibles, expect, ouvrirDemo, test } from "../outils";

/** Le dernier message de #général. */
async function dernierMessage(page: Page, mobile: boolean) {
  const canal = page.getByRole("button", { name: /^général(,|$)/ });
  if (mobile) await canal.tap();
  else await canal.click();
  const zone = mobile ? page.getByRole("region", { name: "#général" }) : page.getByRole("main", { name: "#général" });
  const message = zone.locator(".msg[data-id]").last();
  await expect(message).toBeVisible();
  return message;
}

test("bureau : réagir avec n'importe quel emoji, depuis la barre d'actions ou au bout des réactions", async ({
  page,
  depart,
  isMobile,
}) => {
  test.skip(isMobile, "au téléphone, la feuille d'actions : essai suivant");
  await ouvrirDemo(page, depart);
  const message = await dernierMessage(page, false);
  await message.hover();
  const barre = message.locator(".acts");
  const rapides = barre.getByRole("button", { name: /^Réagir \S/u });
  // Sans emoji récent, les réactions de tous les jours.
  await expect(rapides).toHaveCount(3);
  await expect(rapides.first()).toHaveAccessibleName("Réagir 👍");

  const reagir = barre.getByRole("button", { name: "Réagir", exact: true });
  await reagir.click();
  await expect(reagir).toHaveAttribute("aria-expanded", "true");
  const selecteur = page.getByRole("dialog", { name: "Réagir avec un emoji" });
  await expect(selecteur.getByRole("combobox", { name: "Rechercher un emoji" })).toBeFocused();
  await page.keyboard.type("licorne");
  await expect(selecteur.getByRole("option").first()).toHaveAccessibleName("licorne");
  await page.keyboard.press("Enter");
  await expect(selecteur).toBeHidden();
  const licorne = message.getByRole("button", { name: "🦄 : vous" });
  await expect(licorne).toHaveAttribute("aria-pressed", "true");
  await expect(reagir).toBeFocused();
  // 🦄 passe en tête des réactions rapides.
  await expect(rapides.first()).toHaveAccessibleName("Réagir 🦄");
  await expect(rapides.first()).toHaveAttribute("aria-pressed", "true");

  // Au clavier : Entrée ouvre le sélecteur, Échap le ferme et rend le focus au bouton.
  await page.keyboard.press("Enter");
  await expect(selecteur).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(selecteur).toBeHidden();
  await expect(reagir).toBeFocused();

  // « Ajouter une réaction », au bout des réactions : le même sélecteur.
  await message.getByRole("button", { name: "Ajouter une réaction" }).click();
  await expect(selecteur).toBeVisible();
  await page.keyboard.type("fusée");
  await expect(selecteur.getByRole("option").first()).toHaveAccessibleName("fusée");
  await page.keyboard.press("Enter");
  await expect(message.getByRole("button", { name: "🚀 : vous" })).toBeVisible();

  // Une réaction rapide déjà mise se retire.
  await message.hover();
  await barre.getByRole("button", { name: "Réagir 🦄" }).click();
  await expect(licorne).toBeHidden();
});

test("téléphone : « Plus de réactions » ouvre le sélecteur dans la feuille d'actions", async ({ page, depart, isMobile }) => {
  test.skip(!isMobile, "au bureau, la barre d'actions : essai précédent");
  await ouvrirDemo(page, depart);
  const message = await dernierMessage(page, true);
  const feuille = page.getByRole("dialog", { name: "Actions du message" });
  const ouvrirFeuille = async () => {
    await message.getByRole("button", { name: "Plus d’actions" }).focus();
    await page.keyboard.press("Enter");
    await expect(feuille).toBeVisible();
  };
  await ouvrirFeuille();
  const groupe = feuille.getByRole("group", { name: "Réagir" });
  await expect(groupe.getByRole("button", { name: /^Réagir / })).toHaveCount(6);
  await groupe.getByRole("button", { name: "Plus de réactions" }).tap();

  const selecteur = feuille.getByRole("dialog", { name: "Réagir avec un emoji" });
  await expect(selecteur).toBeVisible();
  await selecteur.getByRole("combobox", { name: "Rechercher un emoji" }).tap();
  await page.keyboard.type("licorne");
  await selecteur.getByRole("option", { name: "licorne" }).tap();
  await expect(feuille).toBeHidden();
  await expect(message.getByRole("button", { name: "🦄 : vous" })).toBeVisible();

  // La feuille suivante propose 🦄 en premier, déjà mise.
  await ouvrirFeuille();
  const premier = groupe.getByRole("button", { name: /^Réagir / }).first();
  await expect(premier).toHaveAccessibleName("Réagir 🦄");
  await expect(premier).toHaveAttribute("aria-pressed", "true");
});

test("téléphone, clavier ouvert : la feuille et les résultats restent au-dessus, sans anneau de focus ensuite", async ({
  page,
  depart,
  isMobile,
}) => {
  test.skip(!isMobile, "le clavier du téléphone");
  await ouvrirDemo(page, depart);
  const message = await dernierMessage(page, true);
  // Appui long, comme au doigt.
  const cadre = await message.boundingBox();
  if (!cadre) throw new Error("message invisible");
  await page.mouse.move(cadre.x + 30, cadre.y + 10);
  await page.mouse.down();
  const feuille = page.getByRole("dialog", { name: "Actions du message" });
  await expect(feuille).toBeVisible();
  await page.mouse.up();
  await feuille.getByRole("button", { name: "Plus de réactions" }).tap();
  const selecteur = feuille.getByRole("dialog", { name: "Réagir avec un emoji" });
  const recherche = selecteur.getByRole("combobox", { name: "Rechercher un emoji" });
  await recherche.tap();
  await page.keyboard.type("coeur");
  // Le clavier de l'iPhone réduit la zone visible, relevée dans --app-h, pas la page :
  // 420 px restent au-dessus de lui.
  await page.addStyleTag({ content: ":root { --app-h: 420px !important; }" });
  const bas = async (cible: Locator) => {
    const boite = await cible.boundingBox();
    return boite ? boite.y + boite.height : Number.POSITIVE_INFINITY;
  };
  await expect.poll(() => bas(feuille)).toBeLessThanOrEqual(420);
  const premier = selecteur.getByRole("option").first();
  await expect(premier).toBeVisible();
  expect(await bas(recherche)).toBeLessThanOrEqual(420);
  expect(await bas(premier)).toBeLessThanOrEqual(420);
  await premier.tap();
  await expect(feuille).toBeHidden();
  // Le focus rendu après la recherche ne montre pas l'anneau du clavier.
  const anneau = await page.evaluate(() => document.activeElement?.matches(":focus-visible") ?? false);
  expect(anneau, `focus sur ${await page.evaluate(() => document.activeElement?.outerHTML.slice(0, 80))}`).toBe(false);
});

/** Appui long sur le dernier message de #général, « Plus de réactions », puis « coeur » dans la recherche. */
async function chercherDansLaFeuille(page: Page) {
  const message = await dernierMessage(page, true);
  const cadre = await message.boundingBox();
  if (!cadre) throw new Error("message invisible");
  await page.mouse.move(cadre.x + 30, cadre.y + 10);
  await page.mouse.down();
  const feuille = page.getByRole("dialog", { name: "Actions du message" });
  await expect(feuille).toBeVisible();
  await page.mouse.up();
  await feuille.getByRole("button", { name: "Plus de réactions" }).tap();
  const selecteur = feuille.getByRole("dialog", { name: "Réagir avec un emoji" });
  await selecteur.getByRole("combobox", { name: "Rechercher un emoji" }).tap();
  await page.keyboard.type("coeur");
  return { feuille, premier: selecteur.getByRole("option").first() };
}

test("téléphone, clavier ouvert : la feuille perd la marge de la barre d'accueil (#304)", async ({ page, depart, isMobile }) => {
  test.skip(!isMobile, "le clavier du téléphone");
  await ouvrirDemo(page, depart);
  // La barre d'accueil de l'iPhone : 34 px sous la feuille, clavier fermé.
  await page.addStyleTag({ content: ":root { --sab: 34px !important; }" });
  const { feuille } = await chercherDansLaFeuille(page);
  const marge = () => feuille.evaluate((el) => getComputedStyle(el).paddingBottom);
  expect(await marge()).toBe("42px");
  // Le clavier s'ouvre : la page rétrécit, comme sur l'iPhone.
  const taille = page.viewportSize();
  if (!taille) throw new Error("taille inconnue");
  await page.setViewportSize({ width: taille.width, height: taille.height - 330 });
  await expect(page.locator("html")).toHaveClass(/\bkeyboard\b/);
  await expect.poll(marge).toBe("8px");
});

test("téléphone, WebView sans focusVisible : pas d'anneau avant une touche du clavier (#304)", async ({
  page,
  depart,
  isMobile,
}) => {
  test.skip(!isMobile, "la feuille du téléphone");
  // Comme la WebView d'Android de l'émulateur (Chrome 133) : focus() ignore l'option focusVisible.
  await page.addInitScript(() => {
    const focus = HTMLElement.prototype.focus;
    HTMLElement.prototype.focus = function (options?: FocusOptions) {
      focus.call(this, { preventScroll: options?.preventScroll });
    };
  });
  await ouvrirDemo(page, depart);
  const { feuille, premier } = await chercherDansLaFeuille(page);
  await premier.tap();
  await expect(feuille).toBeHidden();
  const focus = () =>
    page.evaluate(() => {
      const el = document.activeElement;
      return el ? { anneau: el.matches(":focus-visible"), trait: getComputedStyle(el).outlineStyle } : null;
    });
  // Le navigateur garde l'indication du clavier, mais l'anneau ne se dessine pas…
  expect(await focus()).toEqual({ anneau: true, trait: "none" });
  // … jusqu'à la prochaine touche du clavier.
  await page.keyboard.press("Shift");
  expect(await focus()).toEqual({ anneau: true, trait: "solid" });
});

// Pastilles sous les messages (#315) : leur nom dit l'emoji, le nombre et « vous », et
// leur texte reste lisible, en clair comme en sombre.
for (const theme of ["light", "dark"] as const) {
  test.describe(theme === "light" ? "thème clair" : "thème sombre", () => {
    test.use({ colorScheme: theme });

    test("pastilles : nommées avec l'emoji, le nombre et « vous », bien contrastées (#315)", async ({ page, depart, isMobile }) => {
      await ouvrirDemo(page, depart);
      const ligne = page
        .getByRole("button", { name: /^migration-tchap/ })
        .or(page.getByRole("link", { name: /^migration-tchap/ }))
        .first();
      if (isMobile) await ligne.tap();
      else await ligne.click();
      const pastille = page.getByRole("button", { name: "👍 : 12 personnes", exact: true });
      await expect(pastille).toHaveAttribute("aria-pressed", "false");
      expect(await contrastesFaibles(page, ".reactions"), "pastilles des autres").toEqual([]);
      if (isMobile) await pastille.tap();
      else await pastille.click();
      const mienne = page.getByRole("button", { name: "👍 : vous et 12 autres personnes", exact: true });
      await expect(mienne).toHaveAttribute("aria-pressed", "true");
      expect(await contrastesFaibles(page, ".reactions"), "pastille à vous").toEqual([]);
    });
  });
}
