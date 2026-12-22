// « Tout marquer comme lu… » (#606), dans le menu de l'équipe et dans celui d'une section
// personnelle, et « Marquer comme lu » dans le menu d'un canal (#498) : aucun n'avait
// d'essai de navigateur (#943). En démo, l'équipe ouverte a quatre canaux non lus, un message
// direct non lu, et deux fils non lus parmi « Mes fils ». La liste de ces fils arrive un peu
// après le lancement, comme dans l'app : tant qu'elle manque, la pastille n'en compte qu'un.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const canaux = (page: Page) => page.getByRole("navigation", { name: "Canaux" });
const equipes = (page: Page) => page.getByRole("navigation", { name: "Équipes" });
const section = (page: Page, nom: string) =>
  canaux(page)
    .locator(".section")
    .filter({ has: page.getByRole("button", { name: nom, exact: true }) });
/** La rangée d'un canal, quel que soit son état : « annonces », ou « annonces, 1 non lu ». */
const rangee = (zone: ReturnType<typeof canaux>, nom: string) =>
  zone.getByRole("button", { name: new RegExp(`^${nom}(,|$)`) });
const fenetre = (page: Page) => page.getByRole("alertdialog");
const annonce = (page: Page) => page.locator(".live-region");
const fils = (page: Page) => canaux(page).getByRole("button", { name: /^Fils de discussion/ });

test("équipe : le nombre de canaux est dit, « Annuler » ne change rien, puis ses canaux passent en lus, sans les fils ni les messages directs (#943)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  // « Mes fils » est chargé : le nombre de fils non lus ne changera plus que par l'essai.
  await expect(fils(page)).toHaveAccessibleName("Fils de discussion, 2 fils non lus");
  const ouvrir = async () => {
    await canaux(page).getByRole("button", { name: /^Direction du numérique/ }).click();
    await page
      .getByRole("menu", { name: "Équipe Direction du numérique" })
      .getByRole("menuitem", { name: "Tout marquer comme lu…" })
      .click();
  };

  await ouvrir();
  await expect(fenetre(page)).toHaveAccessibleName("Marquer 4 canaux comme lus ?");
  await expect(fenetre(page)).toContainText("Les canaux non lus de Direction du numérique passeront en lus");
  await expect(fenetre(page)).toContainText("Les fils et les messages directs ne changent pas.");
  await fenetre(page).getByRole("button", { name: "Annuler" }).click();
  await expect(fenetre(page)).toBeHidden();
  await expect(rangee(canaux(page), "annonces")).toHaveAccessibleName("annonces, 1 non lu");
  await expect(equipes(page).getByRole("button", { name: /^Direction du numérique/ })).toHaveAccessibleName(
    "Direction du numérique, 3 mentions",
  );

  await ouvrir();
  await fenetre(page).getByRole("button", { name: "Marquer comme lus" }).click();
  await expect(fenetre(page)).toBeHidden();
  await expect(annonce(page)).toHaveText("4 canaux marqués comme lus.");
  // Les quatre canaux ont quitté « Non lus », sans nombre ni mention, chacun dans sa section.
  await expect(section(page, "Canaux").getByRole("button", { name: "annonces", exact: true })).toBeVisible();
  await expect(
    section(page, "Canaux").getByRole("button", { name: "incidents-prod, sur invitation", exact: true }),
  ).toBeVisible();
  await expect(
    section(page, "Favoris").getByRole("button", { name: "équipe-produit, sur invitation", exact: true }),
  ).toBeVisible();
  await expect(
    section(page, "Migration Mattermost").getByRole("button", { name: "support-utilisateurs", exact: true }),
  ).toBeVisible();
  // L'équipe n'a plus de mention à compter ; les autres équipes gardent leurs non-lus.
  await expect(equipes(page).getByRole("button", { name: /^Direction du numérique/ })).toHaveAccessibleName(
    "Direction du numérique",
  );
  await expect(equipes(page).getByRole("button", { name: /^Projet Atlas/ })).toHaveAccessibleName(
    "Projet Atlas, non lu",
  );
  // Le message direct et les fils attendent toujours.
  await expect(section(page, "Non lus").locator(".srow")).toHaveCount(1);
  await expect(rangee(section(page, "Non lus"), "Marie Lefèvre")).toHaveAccessibleName("Marie Lefèvre, 1 non lu");
  await expect(fils(page)).toHaveAccessibleName("Fils de discussion, 2 fils non lus");
});

test("section personnelle : son seul canal non lu passe en lu ; ensuite, il n'y a plus rien à marquer (#943)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  const ouvrir = async () => {
    await canaux(page).getByRole("button", { name: "Options de la section Migration Mattermost" }).click();
    await page
      .getByRole("menu", { name: "Section Migration Mattermost" })
      .getByRole("menuitem", { name: "Tout marquer comme lu…" })
      .click();
  };

  await ouvrir();
  await expect(fenetre(page)).toHaveAccessibleName("Marquer 1 canal comme lu ?");
  await expect(fenetre(page)).toContainText("Les canaux non lus de la section Migration Mattermost passeront en lus");
  // Une section montre aussi les messages directs qu'on y a rangés : seuls les fils sont mis à part.
  await expect(fenetre(page)).toContainText("Les fils ne changent pas.");
  await fenetre(page).getByRole("button", { name: "Marquer comme lus" }).click();
  await expect(fenetre(page)).toBeHidden();
  await expect(annonce(page)).toHaveText("1 canal marqué comme lu.");
  await expect(
    section(page, "Migration Mattermost").getByRole("button", { name: "support-utilisateurs", exact: true }),
  ).toBeVisible();
  // Les canaux non lus des autres sections n'ont pas bougé.
  await expect(rangee(section(page, "Non lus"), "annonces")).toHaveAccessibleName("annonces, 1 non lu");
  await expect(section(page, "Non lus").locator(".srow")).toHaveCount(4);

  await ouvrir();
  await expect(fenetre(page)).toHaveAccessibleName("Rien à marquer comme lu");
  await expect(fenetre(page)).toContainText("Tous les canaux de la section Migration Mattermost sont déjà lus.");
  await expect(fenetre(page).getByRole("button", { name: "Marquer comme lus" })).toHaveCount(0);
  await fenetre(page).getByRole("button", { name: "Fermer" }).click();
  await expect(fenetre(page)).toBeHidden();
});

test("« Marquer comme lu » dans le menu d'un canal : il perd son nombre, garde sa place jusqu'au prochain canal ouvert, et son menu propose l'inverse (#943)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  const options = canaux(page).getByRole("button", { name: "Options de annonces" });
  await options.click();
  await page.getByRole("menuitem", { name: "Marquer comme lu", exact: true }).click();
  // Lu, sans que le canal soit ouvert, et encore à sa place dans « Non lus » (#857).
  await expect(rangee(section(page, "Non lus"), "annonces")).toHaveAccessibleName("annonces");
  await expect(page.getByRole("heading", { level: 1 })).toHaveText(/général/);
  // Les autres canaux non lus le restent.
  await expect(rangee(canaux(page), "support-utilisateurs")).toHaveAccessibleName("support-utilisateurs, 2 non lus");

  // Le menu propose alors l'inverse.
  await options.click();
  await expect(page.getByRole("menuitem", { name: "Marquer comme non lu", exact: true })).toBeVisible();
  await expect(page.getByRole("menuitem", { name: "Marquer comme lu", exact: true })).toHaveCount(0);
  await page.keyboard.press("Escape");

  // Au prochain canal ouvert, il rejoint sa section.
  await canaux(page).getByRole("button", { name: "café", exact: true }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText(/café/);
  await expect(section(page, "Canaux").getByRole("button", { name: "annonces", exact: true })).toBeVisible();
  await expect(rangee(section(page, "Non lus"), "annonces")).toHaveCount(0);
});
