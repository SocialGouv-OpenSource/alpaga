// Liste des salons (#358) : un salon non lu se repère d'un coup d'œil. Il est en gras, avec
// le nombre de ses non-lus dans une pastille grise, ou la pastille rouge de ses mentions, qui
// passe avant ; une conversation privée y compte ses messages non lus, et une équipe le total
// de ses canaux (#491). Les salons lus passent en retrait. Tout reste lisible, en clair comme
// en sombre. La démo simule le nombre que donne le moteur (#366).
import type { Locator, Page } from "@playwright/test";
import { contrastesFaibles, expect, ouvrirDemo, test } from "../outils";

const canaux = (page: Page) => page.getByRole("navigation", { name: "Canaux" });
const rangee = (page: Page, nom: RegExp) => canaux(page).getByRole("button", { name: nom });
const style = (rang: Locator) =>
  rang.evaluate((e) => {
    const s = getComputedStyle(e);
    return { couleur: s.color, graisse: s.fontWeight };
  });
const fond = (el: Locator) => el.evaluate((e) => getComputedStyle(e).backgroundColor);

for (const theme of ["light", "dark"] as const) {
  test.describe(theme === "light" ? "clair" : "sombre", () => {
    test.use({ colorScheme: theme });

    test("non lus en gras avec leur nombre ou leurs mentions, lus en retrait, tout lisible", async ({
      page,
      depart,
    }) => {
      await ouvrirDemo(page, depart);
      await page.mouse.move(1, 1);
      const annonces = rangee(page, /^annonces, 1 non lu$/);
      const support = rangee(page, /^support-utilisateurs, 2 non lus$/);
      const produit = rangee(page, /^équipe-produit, .*2 mentions$/);
      const cafe = rangee(page, /^café$/);
      // Non lus sans mention : gras, et leur nombre dans une pastille grise.
      const nonLu = await style(annonces);
      expect(nonLu.graisse).toBe("700");
      await expect(annonces.locator(".badge.neutral")).toHaveText("1");
      await expect(support.locator(".badge.neutral")).toHaveText("2");
      await expect(annonces.locator(".srow-dot")).toHaveCount(0);
      // Avec des mentions : la pastille rouge seule.
      await expect(produit.locator(".badge")).toHaveText("2");
      await expect(produit.locator(".badge.neutral, .srow-dot")).toHaveCount(0);
      expect(await fond(produit.locator(".badge"))).not.toBe(await fond(annonces.locator(".badge")));
      // Conversation privée (#491) : ses messages non lus, dans la pastille rouge des mentions.
      const prive = rangee(page, /^Marie Lefèvre, 1 non lu$/);
      await expect(prive.locator(".badge")).toHaveText("1");
      await expect(prive.locator(".badge.neutral, .srow-dot")).toHaveCount(0);
      expect(await fond(prive.locator(".badge"))).toBe(await fond(produit.locator(".badge")));
      // Équipe (#491) : le total des pastilles rouges de ses canaux (2 et 1), sans les
      // conversations privées, qui ne sont dans aucune équipe.
      const equipe = page
        .getByRole("navigation", { name: "Équipes" })
        .getByRole("button", { name: /^Direction du numérique, 3 mentions$/ });
      await expect(equipe.locator(".badge")).toHaveText("3");
      expect(await fond(equipe.locator(".badge"))).toBe(await fond(produit.locator(".badge")));
      // Lu : texte normal, d'une autre couleur, sans pastille.
      const lu = await style(cafe);
      expect(lu.graisse).toBe("400");
      expect(lu.couleur).not.toBe(nonLu.couleur);
      await expect(cafe.locator(".badge, .srow-dot")).toHaveCount(0);
      // Au survol, le salon lu reprend la couleur pleine ; la pastille grise reste visible.
      await cafe.hover();
      await expect.poll(async () => (await style(cafe)).couleur).toBe(nonLu.couleur);
      await annonces.hover();
      expect(await fond(annonces.locator(".badge"))).not.toBe(await fond(annonces));
      // Tous les textes de la colonne, pastilles comprises, restent au-dessus de 4,5:1 (RGAA 3.2).
      await page.mouse.move(1, 1);
      expect(await contrastesFaibles(page, 'nav[aria-label="Canaux"]')).toEqual([]);
    });
  });
}

test("un salon ouvert perd sa pastille ; une fois quitté, il passe en retrait", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await rangee(page, /^annonces, 1 non lu$/).click();
  const annonces = rangee(page, /^annonces$/);
  await expect(annonces).toHaveAttribute("aria-current", "page");
  await expect(annonces.locator(".badge, .srow-dot")).toHaveCount(0);
  await rangee(page, /^général$/).click();
  await expect(annonces).toHaveClass(/\bread\b/);
  await expect(annonces.locator(".badge, .srow-dot")).toHaveCount(0);
});

test("non lu sans nouveau message dans la conversation (réponse de fil) : un point, sans nombre", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await page.getByRole("navigation", { name: "Équipes" }).getByRole("button", { name: /^Projet Atlas/ }).click();
  const atlas = rangee(page, /^atlas-dev, non lu$/);
  await expect(atlas.locator(".srow-dot")).toBeVisible();
  await expect(atlas.locator(".badge")).toHaveCount(0);
});

/** Règle un canal sur « Tous les messages » par le menu « … » de sa rangée. */
async function tousLesMessages(page: Page, nom: string) {
  await canaux(page).getByRole("button", { name: `Options de ${nom}`, exact: true }).click();
  await page.getByRole("menu", { name: `Canal ${nom}`, exact: true }).getByRole("menuitem", { name: "Notifications…" }).click();
  const fenetre = page.getByRole("dialog", { name: `Notifications de #${nom}`, exact: true });
  await fenetre.getByRole("radio", { name: "Tous les messages", exact: true }).check();
  await expect(page.locator('.live-region[role="status"]')).toHaveText(`Notifications de #${nom} : tous les messages`);
  await page.keyboard.press("Escape");
  await expect(fenetre).toBeHidden();
}

test("canal réglé sur « Tous les messages » : sa pastille reste grise, le rouge est pour ses mentions (#491)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  const equipe = page.getByRole("navigation", { name: "Équipes" }).getByRole("button", { name: /^Direction du numérique/ });
  await expect(equipe).toHaveAccessibleName("Direction du numérique, 3 mentions");
  // Sans mention : le nombre de ses non-lus, dans la pastille grise, comme un canal ordinaire.
  await tousLesMessages(page, "annonces");
  const annonces = rangee(page, /^annonces, 1 non lu$/);
  await expect(annonces.locator(".badge.neutral")).toHaveText("1");
  await expect(annonces.locator(".badge:not(.neutral)")).toHaveCount(0);
  // Avec des mentions : leur nombre, en rouge.
  await tousLesMessages(page, "équipe-produit");
  const produit = rangee(page, /^équipe-produit, .*2 mentions$/);
  await expect(produit.locator(".badge:not(.neutral)")).toHaveText("2");
  expect(await fond(produit.locator(".badge"))).not.toBe(await fond(annonces.locator(".badge")));
  // Le total de l'équipe reste celui de ses pastilles rouges.
  await expect(equipe).toHaveAccessibleName("Direction du numérique, 3 mentions");
  await expect(equipe.locator(".badge")).toHaveText("3");
});

test("conversation privée marquée non lue, sans message : un point, sans nombre (#491)", async ({ page, depart }) => {
  // `?marque-non-lu` : dans la démo, la conversation avec Karim Benali est marquée non lue.
  await ouvrirDemo(page, `${depart}${depart.includes("?") ? "&" : "?"}marque-non-lu`);
  const karim = rangee(page, /^Karim Benali, non lu$/);
  await expect(karim.locator(".srow-dot")).toBeVisible();
  await expect(karim.locator(".badge")).toHaveCount(0);
  expect((await style(karim)).graisse).toBe("700");
  // Une conversation qui a un message non lu garde son nombre, en rouge.
  await expect(rangee(page, /^Marie Lefèvre, 1 non lu$/).locator(".badge:not(.neutral)")).toHaveText("1");
});

test("réponse dans un fil où l'on n'a pas participé : un point discret, que l'ouverture du canal efface (#1740)", async ({
  page,
  depart,
}) => {
  // `?reponse-fil` : dans la démo, un fil de #café a une nouvelle réponse.
  await ouvrirDemo(page, `${depart}${depart.includes("?") ? "&" : "?"}reponse-fil`);
  const cafe = rangee(page, /^café(,|$)/);
  await expect(cafe).toHaveAccessibleName("café, nouvelles réponses dans un fil");
  await expect(cafe.locator(".srow-dot")).toBeVisible();
  // Ni gras ni nombre : le canal n'est pas non lu (#502).
  await expect(cafe.locator(".badge")).toHaveCount(0);
  expect((await style(cafe)).graisse).toBe("400");
  await cafe.click();
  await expect(cafe).toHaveAccessibleName("café");
  await expect(cafe.locator(".srow-dot")).toHaveCount(0);
});
