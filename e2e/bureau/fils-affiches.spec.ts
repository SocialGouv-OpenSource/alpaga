// « Mes fils » et « Tous les fils » (#988), en mode démo : le choix de la vue « Fils de
// discussion », ce qu'il montre, et sa tenue d'un chargement à l'autre. Retrouver un fil dans
// « Mes fils » après y avoir répondu a son essai dans `parcours.spec.ts`. La vue suit l'équipe
// ouverte (#1643) : en démo, « Direction du numérique » au départ.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

async function ouvrirLesFils(page: Page) {
  await page.getByRole("navigation", { name: "Canaux" }).getByRole("button", { name: /^Fils de discussion/ }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Fils de discussion");
}
const choix = (page: Page, nom: string) =>
  page.getByRole("group", { name: "Fils affichés" }).getByRole("button", { name: nom, exact: true });
const fils = (page: Page) => page.getByRole("main").getByRole("listitem");

test("« Mes fils » au départ ; « Tous les fils » montre aussi les autres, et le choix est gardé (#988)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await ouvrirLesFils(page);
  await expect(choix(page, "Mes fils")).toHaveAttribute("aria-pressed", "true");
  await expect(choix(page, "Tous les fils")).toHaveAttribute("aria-pressed", "false");
  await expect(page.getByRole("main")).toContainText("Les fils où vous avez participé, dans l’équipe Direction du numérique");
  // Les deux fils où vous avez écrit, le plus récent d'abord : celui d'une conversation privée,
  // et celui d'un canal de l'équipe. « Mes fils » arrive 700 ms après le lancement.
  await expect(fils(page)).toHaveText([
    /^Sophie Martin, Luc Petit .*Nouvelles réponses/,
    /^#équipe-produit .*Nouvelles réponses/,
  ]);

  await choix(page, "Tous les fils").click();
  await expect(choix(page, "Tous les fils")).toHaveAttribute("aria-pressed", "true");
  await expect(choix(page, "Mes fils")).toHaveAttribute("aria-pressed", "false");
  await expect(page.getByRole("main")).toContainText("Les fils dans l’équipe Direction du numérique");
  // Deux fils de plus, où vous n'avez rien écrit.
  await expect(fils(page)).toHaveCount(4);
  await expect(fils(page).filter({ hasText: /^#incidents-prod / })).toHaveCount(1);
  await expect(fils(page).filter({ hasText: /^#migration-tchap / })).toHaveCount(1);

  // Rechargée, la page garde « Tous les fils ».
  await page.reload();
  await ouvrirLesFils(page);
  await expect(choix(page, "Tous les fils")).toHaveAttribute("aria-pressed", "true");
  await expect(fils(page)).toHaveCount(4);

  await choix(page, "Mes fils").click();
  await expect(fils(page)).toHaveCount(2);
  await page.reload();
  await ouvrirLesFils(page);
  await expect(choix(page, "Mes fils")).toHaveAttribute("aria-pressed", "true");
});

test("« Suivre ce fil » le met dans « Mes fils » sans y écrire ; « Ne plus suivre ce fil » l'en retire (#1773)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await ouvrirLesFils(page);
  await expect(fils(page)).toHaveCount(2);
  await choix(page, "Tous les fils").click();
  await fils(page).filter({ hasText: /^#incidents-prod / }).getByRole("button").first().click();
  const fil = page.getByRole("complementary", { name: "Fil de discussion" });
  const suivre = fil.getByRole("button", { name: "Suivre ce fil", exact: true });
  await suivre.focus();
  await page.keyboard.press("Enter");
  const nePlusSuivre = fil.getByRole("button", { name: "Ne plus suivre ce fil" });
  // Le même bouton change de nom : il garde le focus.
  await expect(nePlusSuivre).toBeFocused();
  await expect(page.locator(".toast")).toContainText("Vous suivez ce fil");

  await ouvrirLesFils(page);
  await choix(page, "Mes fils").click();
  await expect(fils(page).filter({ hasText: /^#incidents-prod / })).toHaveCount(1);
  await expect(fils(page)).toHaveCount(3);

  // Par le menu du message qui a lancé le fil, pour un fil où l'on a écrit.
  await fils(page).filter({ hasText: /^#équipe-produit / }).getByRole("button").first().click();
  await expect(fil).toContainText("équipe-produit");
  const origine = fil.locator(".msg[data-event-id]").first();
  await origine.hover();
  await origine.getByRole("button", { name: "Plus d’actions" }).click();
  await page.getByRole("menuitem", { name: "Ne plus suivre ce fil" }).click();
  await expect(suivre).toBeVisible();
  await ouvrirLesFils(page);
  await expect(fils(page)).toHaveCount(2);
  await expect(fils(page).filter({ hasText: /^#équipe-produit / })).toHaveCount(0);
  await choix(page, "Tous les fils").click();
  await expect(fils(page).filter({ hasText: /^#équipe-produit / })).toHaveCount(1);

  // Y écrire le fait suivre de nouveau : qui pose une question attend la réponse.
  await fils(page).filter({ hasText: /^#équipe-produit / }).getByRole("button").first().click();
  await expect(suivre).toBeVisible();
  await fil.getByRole("textbox").fill("Une question de plus");
  await page.keyboard.press("Enter");
  await expect(nePlusSuivre).toBeVisible();
  await ouvrirLesFils(page);
  await choix(page, "Mes fils").click();
  await expect(fils(page).filter({ hasText: /^#équipe-produit / })).toHaveCount(1);
});

test("chaque équipe montre ses fils et ceux des conversations privées ; un fil qui attend ailleurs allume le point de son équipe (#1643)", async ({
  page,
  depart,
}) => {
  const equipe = (nom: RegExp) => page.getByRole("navigation", { name: "Équipes" }).getByRole("button", { name: nom });
  const pastille = page.getByRole("navigation", { name: "Canaux" }).getByRole("button", { name: /^Fils de discussion/ });
  await ouvrirDemo(page, depart);
  await expect(pastille).toHaveAccessibleName("Fils de discussion, 2 fils non lus");

  // Dans « Projet Atlas », le canal #atlas-dev se lit en l'ouvrant ; son fil attend toujours.
  await equipe(/^Projet Atlas/).click();
  await page.getByRole("navigation", { name: "Canaux" }).getByRole("button", { name: /^atlas-dev(,|$)/ }).click();
  await expect(page.getByRole("heading", { level: 1, name: "#atlas-dev" })).toBeVisible();
  await expect(equipe(/^Projet Atlas/)).toHaveAccessibleName("Projet Atlas");
  await ouvrirLesFils(page);
  await expect(page.getByRole("main")).toContainText("dans l’équipe Projet Atlas");
  await expect(fils(page)).toHaveText([/^#atlas-dev /, /^Sophie Martin, Luc Petit /]);

  // Revenu dans l'autre équipe, le fil n'est plus dans la liste : le point de la sienne le dit.
  await equipe(/^Direction du numérique/).click();
  await expect(equipe(/^Projet Atlas/)).toHaveAccessibleName("Projet Atlas, non lu");
  await ouvrirLesFils(page);
  await expect(fils(page)).toHaveText([/^Sophie Martin, Luc Petit /, /^#équipe-produit /]);

  // Le fil lu, le point s'éteint.
  await equipe(/^Projet Atlas/).click();
  await ouvrirLesFils(page);
  await fils(page).first().getByRole("button").click();
  await expect(page.getByRole("complementary", { name: "Fil de discussion" })).toContainText("Revue de code");
  await expect(pastille).toHaveAccessibleName("Fils de discussion, 1 fil non lu");
  await equipe(/^Direction du numérique/).click();
  await expect(equipe(/^Projet Atlas/)).toHaveAccessibleName("Projet Atlas");
});

test("des canaux refusés : une ligne le dit, et les fils restent juste dessous (#1644)", async ({ page, depart }) => {
  await ouvrirDemo(page, `${depart}${depart.includes("?") ? "&" : "?"}refus-fils`);
  await page.getByRole("navigation", { name: "Équipes" }).getByRole("button", { name: /^Communauté dev/ }).click();
  await ouvrirLesFils(page);
  const ligne = page.getByRole("main").getByText("Alpaga n’a pas pu chercher dans 2 canaux : des fils peuvent manquer.");
  await expect(ligne).toBeVisible();
  // Une liste courte : la ligne ne doit pas prendre la place libre et repousser les fils en bas.
  await expect(fils(page)).toHaveCount(2);
  // Du haut de la ligne au premier fil : étirée, elle garderait son bas contre lui. Les deux
  // rectangles se lisent d'un coup, dans la même mise en page.
  const ecart = await fils(page).first().evaluate((fil) => {
    const ligne = fil.closest(".cards")!.querySelector(".cards-note")!;
    return fil.getBoundingClientRect().top - ligne.getBoundingClientRect().top;
  });
  expect(ecart).toBeGreaterThan(0);
  expect(ecart).toBeLessThan(60);
});
