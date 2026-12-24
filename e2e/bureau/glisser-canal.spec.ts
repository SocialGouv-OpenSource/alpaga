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

test("sans favori, glisser un canal ouvre Favoris et Basse priorité au dépôt (#870)", async ({ page, depart }) => {
  test.skip(!!process.env.ALPAGA_SANS_SESSION, "pas de session graphique sur ce runner : joué par « Glisser-déposer sur macOS »");
  await ouvrirDemo(page, depart);
  // La démo a deux favoris : les ranger ailleurs, par leur menu.
  for (const nom of ["équipe-produit", "Marie Lefèvre"]) {
    await canaux(page).getByRole("button", { name: `Options de ${nom}` }).focus();
    await page.keyboard.press("Enter");
    await page.getByRole("menu").getByRole("menuitemradio", { name: /^(Canaux|Messages directs)$/ }).click();
  }
  await expect(section(page, "Favoris")).toHaveCount(0);
  await expect(section(page, "Basse priorité")).toHaveCount(0);
  await immobile(page);

  const milieu = async (el: ReturnType<typeof rangee>) => {
    const b = (await el.boundingBox())!;
    return [b.x + b.width / 2, b.y + b.height / 2] as const;
  };
  /** Prend la rangée `nom` et la soulève, sans la lâcher. */
  const soulever = async (nom: string) => {
    const [x, y] = await milieu(rangee(page, nom));
    await page.mouse.move(x, y);
    await page.mouse.down();
    await page.mouse.move(x, y + 8, { steps: 4 });
  };

  // Lâché hors d'une section : rien ne bouge, et les zones repartent.
  await soulever("café");
  await expect(section(page, "Favoris")).toContainText("Déposez un canal ici.");
  await expect(section(page, "Basse priorité")).toContainText("Déposez un canal ici.");
  await page.mouse.move(...(await milieu(page.getByRole("button", { name: /^Aller à ou rechercher/ }))), { steps: 4 });
  await page.mouse.up();
  await expect(section(page, "Favoris")).toHaveCount(0);
  await expect(section(page, "Canaux").getByRole("button", { name: /^café(,|$)/ })).toBeVisible();

  // Déposé sur Favoris : la section reste, avec le canal. Près du bord, le navigateur fait
  // défiler la liste pendant le geste : viser la zone là où elle est, comme on la suit des yeux.
  await soulever("café");
  await expect(async () => {
    await page.mouse.move(...(await milieu(section(page, "Favoris"))), { steps: 4 });
    await expect(section(page, "Favoris")).toHaveClass(/\bdrop-over\b/, { timeout: 200 });
  }).toPass({ timeout: 5000 });
  await page.mouse.up();
  await expect(section(page, "Favoris").getByRole("button", { name: /^café(,|$)/ })).toBeVisible();
  await expect(section(page, "Basse priorité")).toHaveCount(0);
});

test("les zones s'ouvrent sans que les sections visées bougent sous le pointeur (#870)", async ({ page, depart }) => {
  test.skip(!!process.env.ALPAGA_SANS_SESSION, "pas de session graphique sur ce runner : joué par « Glisser-déposer sur macOS »");
  await ouvrirDemo(page, depart);
  await immobile(page);
  // Les favoris de la démo ont des non-lus : regroupés en tête, ils laissent Favoris vide.
  await expect(section(page, "Favoris")).toHaveCount(0);
  const hauteur = async () => Math.round((await section(page, "Migration Mattermost").boundingBox())!.y);
  const avant = await hauteur();
  const source = section(page, "Non lus").locator(".srow").first();
  const b = (await source.boundingBox())!;
  await page.mouse.move(b.x + 40, b.y + 10);
  await page.mouse.down();
  await page.mouse.move(b.x + 40, b.y + 18, { steps: 4 });
  await expect(section(page, "Basse priorité")).toContainText("Déposez un canal ici.");
  expect(Math.abs((await hauteur()) - avant)).toBeLessThanOrEqual(1);
  await page.mouse.up();
  await expect(section(page, "Basse priorité")).toHaveCount(0);
  expect(Math.abs((await hauteur()) - avant)).toBeLessThanOrEqual(1);
});
