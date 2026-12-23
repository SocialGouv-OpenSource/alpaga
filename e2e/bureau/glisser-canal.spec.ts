// Glisser un canal sur une section (#743), comme dans Mattermost : il y est rangé, comme
// avec « Ranger dans » du menu « … » de sa rangée, qui reste la voie au clavier.
import type { Page } from "@playwright/test";
import { expect, immobile, ouvrirDemo, test } from "../outils";

const canaux = (page: Page) => page.getByRole("navigation", { name: "Canaux" });
const rangee = (page: Page, nom: string) => canaux(page).getByRole("button", { name: new RegExp(`^${nom}(,|$)`) });
const section = (page: Page, nom: string) =>
  canaux(page)
    .locator(".section")
    .filter({ has: page.getByRole("button", { name: nom, exact: true }) });

test("un canal glissé sur une section y est rangé ; une section qui ne le prend pas le laisse", async ({
  page,
  depart,
  browserName,
}) => {
  // Le runner du Mac de l'utilisateur (checks.yml, « navigateurs-mac ») : son compte n'a pas de
  // session graphique, et WebKit n'y finit pas le geste. « glisser-mac » le joue chez GitHub.
  test.skip(!!process.env.ALPAGA_SANS_SESSION, "pas de session graphique sur ce runner : joué par « Glisser-déposer sur macOS »");
  await ouvrirDemo(page, depart);
  await immobile(page);
  await expect(section(page, "Canaux").getByRole("button", { name: /^café(,|$)/ })).toBeVisible();
  await rangee(page, "café").dragTo(canaux(page).getByRole("button", { name: "Migration Mattermost", exact: true }));
  await expect(section(page, "Migration Mattermost").getByRole("button", { name: /^café(,|$)/ })).toBeVisible();
  await expect(section(page, "Canaux").getByRole("button", { name: /^café(,|$)/ })).toHaveCount(0);
  // La rangée recréée reprend le focus que le clic lui avait donné : il ne tombe pas sur la page.
  // WebKit sur Mac ne donne pas le focus à un bouton cliqué : il n'y a alors rien à rendre.
  if (!(browserName === "webkit" && process.platform === "darwin")) {
    await expect(page.locator("body")).not.toBeFocused();
  }

  // Une conversation privée ne va pas dans « Canaux » : elle reste où elle est.
  await rangee(page, "Karim Benali").dragTo(canaux(page).getByRole("button", { name: "Canaux", exact: true }));
  await expect(section(page, "Messages directs").getByRole("button", { name: /^Karim Benali(,|$)/ })).toBeVisible();
  await expect(section(page, "Canaux").getByRole("button", { name: /^Karim Benali(,|$)/ })).toHaveCount(0);
});
