// Appel de groupe en cours dans un canal (#1160), en mode démo : le combiné et le nombre de
// participants dans la liste, le bandeau sous l'en-tête, et « Ouvrir dans Tchap web ». Avec
// `?appel-qui-passe`, un appel commence dans #général une minute après l'ouverture, une
// deuxième personne y entre, puis il finit : l'horloge de la page saute de minute en minute.
import type { Page } from "@playwright/test";
import { expect, guetter, ouvrirDemo, test } from "../outils";

const canaux = (page: Page) => page.getByRole("navigation", { name: "Canaux" });
const bandeau = (page: Page) => page.getByRole("main").getByRole("group", { name: "Appel de groupe", exact: true });
const annonce = (page: Page) => page.locator(".live-region");

test("un appel en cours se voit dans la liste et sous l'en-tête ; le bouton ouvre le canal dans Tchap web (#1160)", async ({
  page,
  depart,
}) => {
  await page.addInitScript(() => {
    const ouvertes: string[] = [];
    Object.assign(window, { ouvertes, open: (adresse: string) => (ouvertes.push(adresse), null) });
  });
  await ouvrirDemo(page, depart);
  const rangee = canaux(page).getByRole("button", {
    name: "migration-tchap, appel de groupe en cours, 3 participants",
    exact: true,
  });
  await expect(rangee.locator(".srow-call")).toHaveText("3");
  // #général, ouvert au lancement, n'a pas d'appel.
  await expect(bandeau(page)).toHaveCount(0);

  const dit = await guetter(annonce(page));
  await rangee.click();
  await expect(bandeau(page)).toContainText("Appel de groupe en cours · 3 participants");
  await expect.poll(dit).toContain("Appel de groupe en cours dans #migration-tchap, 3 participants");

  await bandeau(page).getByRole("button", { name: "Ouvrir dans Tchap web", exact: true }).click();
  expect(await page.evaluate(() => (window as unknown as { ouvertes: string[] }).ouvertes)).toEqual([
    "https://tchap.gouv.fr/#/room/migration",
  ]);
});

test("canal en sourdine : l'appel se voit toujours, sans compter comme un non-lu (#1160)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await canaux(page).getByRole("button", { name: /^migration-tchap(,|$)/ }).click();
  await page.getByRole("main").getByRole("button", { name: "#migration-tchap", exact: true }).click();
  await page.getByRole("menuitemradio", { name: "Aucune" }).click();
  const rangee = canaux(page).getByRole("button", {
    name: "migration-tchap, notifications coupées, appel de groupe en cours, 3 participants",
    exact: true,
  });
  await expect(rangee.locator(".srow-call")).toHaveText("3");
  await expect(rangee.locator(".badge, .srow-dot")).toHaveCount(0);
});

test("dans le canal ouvert, l'appel apparaît, son nombre change sans être redit, puis il disparaît (#1160)", async ({
  page,
  depart,
}) => {
  await page.clock.install();
  await ouvrirDemo(page, `${depart}${depart.includes("?") ? "&" : "?"}appel-qui-passe`);
  const rangee = canaux(page).getByRole("button", { name: /^général(,|$)/ });
  await expect(rangee).toHaveAccessibleName("général");
  await expect(bandeau(page)).toHaveCount(0);

  const dit = await guetter(annonce(page));
  await page.clock.fastForward("01:00");
  await expect(bandeau(page)).toContainText("Appel de groupe en cours · 1 participant");
  await expect(rangee).toHaveAccessibleName("général, appel de groupe en cours, 1 participant");
  await expect.poll(dit).toContain("Appel de groupe en cours dans #général, 1 participant");

  await page.clock.fastForward("01:00");
  await expect(bandeau(page)).toContainText("Appel de groupe en cours · 2 participants");
  await expect(rangee).toHaveAccessibleName("général, appel de groupe en cours, 2 participants");

  await page.clock.fastForward("01:00");
  await expect(bandeau(page)).toHaveCount(0);
  await expect(rangee).toHaveAccessibleName("général");
  // Dit une fois, au début : ni l'arrivée ni la fin ne sont annoncées.
  expect((await dit()).filter((texte) => texte.includes("Appel de groupe"))).toEqual([
    "Appel de groupe en cours dans #général, 1 participant",
  ]);
});
