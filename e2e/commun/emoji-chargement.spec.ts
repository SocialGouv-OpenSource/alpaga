// Sélecteur d'emoji (#219) : la liste se charge à part, la première fois. Une catégorie
// touchée pendant « Chargement… » est gardée : la grille y va dès que la liste arrive.
import { expect, ouvrirDemo, test } from "../outils";

test("catégorie choisie pendant le chargement : la grille y va à l'arrivée de la liste", async ({
  page,
  depart,
  isMobile,
}) => {
  // La liste des emojis est retenue jusqu'à ce que la catégorie soit choisie.
  let laisser = () => {};
  const retenue = new Promise<void>((fin) => (laisser = fin));
  await page.route("**/assets/compact-*.js", async (route) => {
    await retenue;
    await route.continue();
  });
  await ouvrirDemo(page, depart);
  const general = page.getByRole("button", { name: "général", exact: true });
  if (isMobile) await general.tap();
  const emoji = page.getByRole("button", { name: "Insérer un emoji" }).last();
  if (isMobile) await emoji.tap();
  else await emoji.click();
  const selecteur = page.getByRole("dialog", { name: "Emoji" });
  await expect(selecteur.getByText("Chargement…")).toBeVisible();
  const drapeaux = selecteur.getByRole("button", { name: "Drapeaux" });
  if (isMobile) await drapeaux.tap();
  else await drapeaux.click();
  laisser();
  await expect(selecteur.getByRole("group", { name: "Drapeaux" })).toBeInViewport();
});
