// Options de l'équipe au téléphone (#985), en mode démo : la feuille s'ouvre en touchant le
// nom de l'équipe, en haut de la liste des canaux. « Tout marquer comme lu » (#606) n'y
// avait aucun essai. En démo, l'équipe ouverte a quatre canaux non lus et un message direct
// non lu ; les fils ont leur propre compte, dans l'onglet « Fils ».
import type { Page } from "@playwright/test";
import { enAttente, expect, ouvrirDemo, test } from "../outils";

const ecranCanaux = (page: Page) => page.getByRole("region", { name: "Canaux" });
const onglets = (page: Page) => page.getByRole("navigation", { name: "Sections" });
const rangee = (page: Page, nom: string) => ecranCanaux(page).getByRole("button", { name: new RegExp(`^${nom}(,|$)`) });
const fenetre = (page: Page) => page.getByRole("alertdialog");

/** Touche le nom de l'équipe, puis « Tout marquer comme lu » dans sa feuille. */
async function toutMarquer(page: Page) {
  await ecranCanaux(page).getByRole("heading", { level: 1 }).getByRole("button").tap();
  const feuille = page.getByRole("dialog", { name: "Options de l’équipe" });
  await expect(feuille).toContainText("Direction du numérique");
  await feuille.getByRole("button", { name: "Tout marquer comme lu" }).tap();
  await expect(feuille).toBeHidden();
}

test("« Tout marquer comme lu » : le nombre de canaux est dit, « Annuler » ne change rien, puis les canaux passent en lus, sans les fils ni les messages directs (#985)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  const fils = onglets(page).getByRole("button", { name: /^Fils/ });
  // Les fils où l'on a participé sont connus : deux attendent, ils ne doivent pas changer.
  await expect(fils).toHaveAccessibleName("Fils, 2 fils non lus");
  await expect(onglets(page).getByRole("button", { name: /^Mentions/ })).toHaveAccessibleName("Mentions, 4 non lues");

  await toutMarquer(page);
  await expect(fenetre(page)).toHaveAccessibleName("Marquer 4 canaux comme lus ?");
  await expect(fenetre(page)).toContainText("Les canaux non lus de Direction du numérique passeront en lus");
  await expect(fenetre(page)).toContainText("Les fils et les messages directs ne changent pas.");
  await fenetre(page).getByRole("button", { name: "Annuler" }).tap();
  await expect(fenetre(page)).toBeHidden();
  await expect(rangee(page, "annonces")).toHaveAccessibleName("annonces, 1 non lu");
  await expect(rangee(page, "équipe-produit")).toHaveAccessibleName("équipe-produit, sur invitation, 2 mentions");

  await toutMarquer(page);
  await fenetre(page).getByRole("button", { name: "Marquer comme lus" }).tap();
  await expect(fenetre(page)).toBeHidden();
  // Les quatre canaux n'ont plus ni nombre ni mention.
  await expect(rangee(page, "annonces")).toHaveAccessibleName("annonces");
  await expect(rangee(page, "support-utilisateurs")).toHaveAccessibleName("support-utilisateurs");
  await expect(rangee(page, "incidents-prod")).toHaveAccessibleName("incidents-prod, sur invitation");
  await expect(rangee(page, "équipe-produit")).toHaveAccessibleName("équipe-produit, sur invitation");
  // Le message direct attend toujours, seul dans « Non lus » ; il reste la seule mention comptée.
  await expect(rangee(page, "Marie Lefèvre")).toHaveAccessibleName("Marie Lefèvre, 1 non lu");
  await expect(onglets(page).getByRole("button", { name: /^Mentions/ })).toHaveAccessibleName("Mentions, 1 non lue");
  await expect(onglets(page).getByRole("button", { name: /^Canaux/ })).toHaveAccessibleName("Canaux, messages non lus");
  // Les fils n'ont pas bougé.
  await expect(fils).toHaveAccessibleName("Fils, 2 fils non lus");

  // Ensuite, il n'y a plus rien à marquer : la fenêtre le dit, sans bouton pour le faire.
  await toutMarquer(page);
  await expect(fenetre(page)).toHaveAccessibleName("Rien à marquer comme lu");
  await expect(fenetre(page)).toContainText("Tous les canaux de Direction du numérique sont déjà lus.");
  await expect(fenetre(page).getByRole("button", { name: "Marquer comme lus" })).toHaveCount(0);
  await fenetre(page).getByRole("button", { name: "Fermer" }).tap();
  await expect(fenetre(page)).toBeHidden();
});

test("« Tout marquer comme lu » : le résultat est annoncé aux lecteurs d'écran (#985)", async ({ page, depart }) => {
  // Aujourd'hui, le téléphone ne rend pas les annonces dites sans être montrées.
  enAttente("#997");
  await ouvrirDemo(page, depart);
  await toutMarquer(page);
  await fenetre(page).getByRole("button", { name: "Marquer comme lus" }).tap();
  await expect(page.locator(".live-region")).toHaveText("4 canaux marqués comme lus.");
});
