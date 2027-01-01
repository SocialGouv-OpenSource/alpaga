// Liste des salons au téléphone (#410), comme au bureau (#384) : un salon non lu est en gras,
// avec le nombre de ses non-lus dans une pastille grise, ou la pastille rouge de ses
// mentions, qui passe avant ; une conversation privée y compte ses messages non lus (#491).
// Les salons lus passent en retrait. Tout reste lisible, en clair comme en sombre. La démo
// simule le nombre que donne le moteur (#366).
import type { Locator, Page } from "@playwright/test";
import { appuiLong, contrastesFaibles, expect, ouvrirDemo, test } from "../outils";

const LISTE = 'section[aria-label="Canaux"]';
const ecranCanaux = (page: Page) => page.getByRole("region", { name: "Canaux" });
const rangee = (page: Page, nom: RegExp) => ecranCanaux(page).getByRole("button", { name: nom });
/** Couleur de la rangée, graisse de son nom. */
const style = (rang: Locator) =>
  rang.evaluate((e) => ({
    couleur: getComputedStyle(e).color,
    graisse: getComputedStyle(e.querySelector(".m-row-name") ?? e).fontWeight,
  }));
const fond = (el: Locator) => el.evaluate((e) => getComputedStyle(e).backgroundColor);

for (const theme of ["light", "dark"] as const) {
  test.describe(theme === "light" ? "clair" : "sombre", () => {
    test.use({ colorScheme: theme });

    test("non lus en gras avec leur nombre ou leurs mentions, lus en retrait, tout lisible", async ({ page, depart }) => {
      await ouvrirDemo(page, depart);
      const annonces = rangee(page, /^annonces, 1 non lu$/);
      const support = rangee(page, /^support-utilisateurs, 2 non lus$/);
      const produit = rangee(page, /^équipe-produit, .*2 mentions$/);
      const prive = rangee(page, /^Marie Lefèvre, 1 non lu$/);
      const cafe = rangee(page, /^café$/);
      // Non lus sans mention : gras, et leur nombre dans une pastille grise, sans point.
      const nonLu = await style(annonces);
      expect(nonLu.graisse).toBe("700");
      await expect(annonces.locator(".badge.neutral")).toHaveText("1");
      await expect(support.locator(".badge.neutral")).toHaveText("2");
      await expect(annonces.locator(".m-unread-dot")).toHaveCount(0);
      // Avec des mentions : la pastille rouge seule, d'une autre couleur que la grise.
      await expect(produit.locator(".badge")).toHaveText("2");
      await expect(produit.locator(".badge.neutral, .m-unread-dot")).toHaveCount(0);
      expect(await fond(produit.locator(".badge"))).not.toBe(await fond(annonces.locator(".badge")));
      // Conversation privée (#491) : ses messages non lus, dans la pastille rouge des mentions.
      await expect(prive.locator(".badge")).toHaveText("1");
      await expect(prive.locator(".badge.neutral, .m-unread-dot")).toHaveCount(0);
      expect(await fond(prive.locator(".badge"))).toBe(await fond(produit.locator(".badge")));
      // Lu : texte normal, en retrait, sans pastille.
      const lu = await style(cafe);
      expect(lu.graisse).toBe("400");
      expect(lu.couleur).not.toBe(nonLu.couleur);
      await expect(cafe.locator(".badge, .m-unread-dot")).toHaveCount(0);
      // Tous les textes de la liste, pastilles comprises, restent au-dessus de 4,5:1 (RGAA 3.2).
      expect(await contrastesFaibles(page, LISTE)).toEqual([]);
    });
  });
}

test("un salon ouvert, puis quitté, passe en retrait sans pastille", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await rangee(page, /^annonces, 1 non lu$/).tap();
  await expect(page.getByRole("region", { name: "#annonces", exact: true })).toBeVisible();
  await page.getByRole("button", { name: "Retour aux canaux" }).tap();
  const annonces = rangee(page, /^annonces$/);
  await expect(annonces).toHaveClass(/\bread\b/);
  await expect(annonces.locator(".badge, .m-unread-dot")).toHaveCount(0);
});

test("non lu sans nouveau message dans la conversation (réponse de fil) : un point, sans nombre", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await ecranCanaux(page).getByRole("button", { name: /^Équipes/ }).tap();
  await page.getByRole("dialog", { name: "Équipes" }).getByRole("button", { name: /^Projet Atlas/ }).tap();
  const atlas = rangee(page, /^atlas-dev, non lu$/);
  await expect(atlas.locator(".m-unread-dot")).toBeVisible();
  await expect(atlas.locator(".badge")).toHaveCount(0);
});

test("réponse dans un fil où l'on n'a pas participé : un point discret, effacé par l'ouverture ou « Marquer comme lu » (#1786)", async ({
  page,
  depart,
}) => {
  // `?reponse-fil` : dans la démo, un fil de #café a une nouvelle réponse.
  const adresse = `${depart}${depart.includes("?") ? "&" : "?"}reponse-fil`;
  await ouvrirDemo(page, adresse);
  const marquee = rangee(page, /^café, nouvelles réponses dans un fil$/);
  const lue = rangee(page, /^café$/);
  await expect(marquee.locator(".m-unread-dot")).toBeVisible();
  // Ni gras ni nombre : le canal n'est pas non lu (#502).
  await expect(marquee.locator(".badge")).toHaveCount(0);
  expect((await style(marquee)).graisse).toBe("400");

  // « Marquer comme lu », dans les options du canal : appui long sur sa rangée.
  await appuiLong(page, marquee);
  const options = page.getByRole("dialog", { name: "Options du canal" });
  await expect(options).toBeVisible();
  await page.mouse.up();
  await options.getByRole("button", { name: "Marquer comme lu", exact: true }).tap();
  await expect(lue).toBeVisible();
  await expect(lue.locator(".m-unread-dot")).toHaveCount(0);

  // Ouvrir le canal l'efface aussi.
  await ouvrirDemo(page, adresse);
  await marquee.tap();
  await page.getByRole("button", { name: "Retour aux canaux" }).tap();
  await expect(lue).toBeVisible();
  await expect(lue.locator(".m-unread-dot")).toHaveCount(0);
});

test("réponse dans un fil : rien en sourdine, et le point revient une fois la sourdine levée (#1818)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, `${depart}${depart.includes("?") ? "&" : "?"}reponse-fil`);
  const cafe = rangee(page, /^café(,|$)/);
  await expect(cafe).toHaveAccessibleName(/nouvelles réponses dans un fil/);
  /** Le niveau de notifications, sans ouvrir le canal : l'ouvrir effacerait le point. */
  const regler = async (niveau: RegExp) => {
    await appuiLong(page, cafe);
    const options = page.getByRole("dialog", { name: "Options du canal" });
    await expect(options).toBeVisible();
    await page.mouse.up();
    await options.getByRole("button", { name: /^Notifications/ }).tap();
    const feuille = page.getByRole("dialog", { name: "Notifications de #café", exact: true });
    await feuille.getByRole("radio", { name: niveau }).tap();
    await expect(feuille.getByRole("radio", { name: niveau })).toBeChecked();
    await feuille.getByRole("button", { name: "Fermer", exact: true }).tap();
    await expect(feuille).toBeHidden();
  };
  await regler(/^Aucune \(sourdine\)/);
  await expect(cafe).not.toHaveAccessibleName(/nouvelles réponses/);
  await expect(cafe.locator(".m-unread-dot")).toHaveCount(0);
  await regler(/^Par défaut/);
  await expect(cafe).toHaveAccessibleName(/nouvelles réponses dans un fil/);
  await expect(cafe.locator(".m-unread-dot")).toBeVisible();
});

test("réponse dans un fil : « Tout marquer comme lu » compte le canal, et efface son point (#1818)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, `${depart}${depart.includes("?") ? "&" : "?"}reponse-fil`);
  const cafe = rangee(page, /^café(,|$)/);
  await expect(cafe.locator(".m-unread-dot")).toBeVisible();
  await ecranCanaux(page).getByRole("heading", { level: 1 }).getByRole("button").tap();
  await page
    .getByRole("dialog", { name: "Options de l’équipe" })
    .getByRole("button", { name: "Tout marquer comme lu" })
    .tap();
  const fenetre = page.getByRole("alertdialog");
  // Les quatre canaux non lus de la démo, et #café.
  await expect(fenetre).toHaveAccessibleName("Marquer 5 canaux comme lus ?");
  await fenetre.getByRole("button", { name: "Marquer comme lus" }).tap();
  await expect(fenetre).toBeHidden();
  await expect(cafe).toHaveAccessibleName("café");
  await expect(cafe.locator(".m-unread-dot")).toHaveCount(0);
});
