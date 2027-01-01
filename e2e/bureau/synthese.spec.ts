// Canal « Synthèse » de la barre latérale (#1022). La démo ne l'active qu'avec un drapeau :
// `?synthese` (trois synthèses, la dernière non lue ; « Actualiser » en écrit une quatrième),
// `?synthese-vide` (aucune synthèse), `?synthese-erreur` (la dernière exécution a échoué, et
// « Actualiser » échoue encore) et `?synthese-hostile` (ce qu'un modèle trompé pourrait rendre).
// Le vrai moteur, son modèle et l'activation ne passent pas ici.
import type { Locator, Page } from "@playwright/test";
import { depuisLeDebut, expect, focusSansIndication, listesMalFormees, ouvrirDemo, parcours, sansNom, test } from "../outils";

const avec = (depart: string, drapeau: string) => `${depart}${depart.includes("?") ? "&" : "?"}${drapeau}`;
const ligne = (page: Page) => page.getByRole("navigation", { name: "Canaux" }).getByRole("button", { name: /^Synthèse/ });
const vue = (page: Page) => page.getByRole("main", { name: "Synthèse" });
const liste = (page: Page) => page.locator("main .cards");
const defilement = (page: Page) => liste(page).evaluate((el) => el.scrollTop);
/** L'élément tient-il dans sa largeur, sans rien qui dépasse ? */
const sansDebord = (el: Locator) => el.evaluate((e) => e.scrollWidth <= e.clientWidth);

/** Ouvre la démo et la vue « Synthèse », et attend ses `n` synthèses. */
async function ouvrirSynthese(page: Page, depart: string, drapeau: string, n: number) {
  await ouvrirDemo(page, avec(depart, drapeau));
  await ligne(page).click();
  const syntheses = vue(page).getByRole("article");
  await expect(syntheses).toHaveCount(n);
  return syntheses;
}

/** Arrête l'horloge de la page : la réponse de la démo à « Actualiser » n'arrive qu'avec `passer`. */
async function arreterLHorloge(page: Page) {
  await page.clock.pauseAt(new Date(Date.now() + 2000));
}
async function passer(page: Page, ms: number) {
  for (let reste = ms; reste > 0; reste -= 100) await page.clock.runFor(100);
}

test("la ligne et son non-lu, les trois synthèses, puis le non-lu s'éteint", async ({ page, depart }) => {
  await ouvrirDemo(page, avec(depart, "synthese"));
  await expect(ligne(page)).toHaveAccessibleName("Synthèse, 1 synthèse non lue");
  await expect(ligne(page).locator(".badge")).toHaveText("1");
  await expect(ligne(page)).not.toHaveAttribute("aria-current", "page");

  await ligne(page).click();
  const syntheses = vue(page).getByRole("article");
  await expect(syntheses).toHaveCount(3);
  await expect(page).toHaveTitle("Synthèse – Alpaga");
  await expect(ligne(page)).toHaveAttribute("aria-current", "page");
  await expect(ligne(page)).not.toHaveAttribute("aria-pressed");
  // La vue ouverte, le repère de lecture avance : plus de non-lu dans la barre latérale.
  await expect(ligne(page)).toHaveAccessibleName("Synthèse");
  await expect(ligne(page).locator(".badge")).toHaveCount(0);

  // De la plus ancienne à la plus récente, seule la dernière « Nouvelle ».
  await expect(syntheses.getByRole("heading", { level: 2 })).toHaveText([
    "Bascule vers Tchap : le calendrier est fixé",
    "Incident sur la prise de rendez-vous, démo de vendredi",
    "Point sur la migration et fin de l’incident",
  ]);
  await expect(syntheses.nth(2)).toContainText("Nouvelle");
  await expect(syntheses.nth(1)).not.toContainText("Nouvelle");
  // Chaque synthèse porte le nom de son titre, et les textes venus du modèle règlent seuls leur sens d'écriture.
  await expect(vue(page).getByRole("article", { name: "Point sur la migration et fin de l’incident" })).toHaveCount(1);
  for (const texte of ["h2", "h4", "p"]) {
    await expect(syntheses.nth(1).locator(texte).first()).toHaveAttribute("dir", "auto");
  }
  await expect(
    syntheses.nth(1).getByRole("list", { name: "Messages d’origine : Relire la maquette avant jeudi" }),
  ).toHaveCount(1);

  // Les points par importance, ce qui presse d'abord ; volume, période et messages restés hors de la synthèse.
  await expect(syntheses.nth(1).getByRole("heading", { level: 3 })).toHaveText(["À traiter", "Important", "À savoir"]);
  await expect(syntheses.nth(0).getByRole("heading", { level: 3 })).toHaveText(["Important", "À savoir"]);
  await expect(syntheses.nth(1)).toContainText("42 messages dans 6 canaux");
  await expect(syntheses.nth(1)).toContainText("des messages sont restés hors de la synthèse");
  await expect(syntheses.nth(2)).not.toContainText("restés hors de la synthèse");
  // Un point sans message d'origine n'a que son résumé : pas de liste vide.
  await expect(syntheses.nth(0)).toContainText("Aucune action n’est attendue de votre part avant la bascule.");
  await expect(syntheses.nth(0).getByRole("list")).toHaveCount(1);
  await expect(vue(page).getByRole("status").filter({ hasText: "Dernière vérification" })).toHaveText(
    "Dernière vérification à 11:45.",
  );
  await expect(vue(page).getByRole("alert")).toBeEmpty();

  expect(await sansNom(vue(page))).toEqual([]);
  expect(await listesMalFormees(page)).toEqual([]);
});

test.describe("fenêtre de 960 × 600", () => {
  test.use({ viewport: { width: 960, height: 600 } });

  test("la vue s'ouvre sur le début de la synthèse la plus récente", async ({ page, depart }) => {
    const syntheses = await ouvrirSynthese(page, depart, "synthese", 3);
    // Plus haute que l'écran, elle se lit depuis son titre : date, « Nouvelle » et premier groupe en vue.
    await expect(syntheses.nth(2).getByRole("heading", { level: 2 })).toBeInViewport({ ratio: 1 });
    await expect(syntheses.nth(2).getByText("Nouvelle")).toBeInViewport({ ratio: 1 });
    await expect(syntheses.nth(2).getByRole("heading", { level: 3 }).first()).toBeInViewport({ ratio: 1 });
    await expect(syntheses.nth(0).getByRole("heading", { level: 2 })).not.toBeInViewport();
  });
});

test("une source ouvre son message, dans son canal ou dans son fil", async ({ page, depart }) => {
  const syntheses = await ouvrirSynthese(page, depart, "synthese", 3);

  // Un message de la conversation principale : son canal remplace la Synthèse.
  await syntheses.nth(1).getByRole("button", { name: /tu nous fais le point sur la bascule/ }).click();
  await expect(page.getByRole("main", { name: "#général" })).toBeVisible();
  // Le message lui-même est montré : il prend le focus, comme au clic sur un résultat de recherche.
  await expect(page.locator('main .msg[data-id="g2"]')).toBeInViewport();
  await expect(page.locator('main .msg[data-id="g2"]')).toBeFocused();
  await expect(ligne(page)).not.toHaveAttribute("aria-current", "page");

  // Une réponse d'un fil : le fil s'ouvre sur elle, dans son canal.
  await ligne(page).click();
  await vue(page).getByRole("article").nth(1).getByRole("button", { name: /quota mémoire relevé/ }).click();
  await expect(page.getByRole("main", { name: "#incidents-prod" })).toBeVisible();
  const fil = page.getByRole("complementary", { name: "Fil de discussion" });
  await expect(fil.locator('.msg[data-id="i1r2"]')).toBeInViewport();
  await expect(fil.locator('.msg[data-id="i1r2"]')).toBeFocused();
});

test("« Actualiser » : occupé pendant l'exécution, puis une synthèse de plus, lue aussitôt", async ({ page, depart }) => {
  await page.clock.install();
  const syntheses = await ouvrirSynthese(page, depart, "synthese", 3);
  await expect(ligne(page)).toHaveAccessibleName("Synthèse");
  const actualiser = vue(page).getByRole("button", { name: "Actualiser" });
  await expect(actualiser).toBeEnabled();

  await arreterLHorloge(page);
  // Au clavier : sur Mac, WebKit ne donne pas le focus au bouton cliqué, et le clic retire
  // celui que le bouton avait. Seul le clavier montre que le bouton occupé le garde.
  await actualiser.focus();
  await page.keyboard.press("Enter");
  await expect(actualiser).toBeDisabled();
  await expect(actualiser).toHaveAttribute("aria-busy", "true");
  // Occupé, le bouton garde le focus : le clavier ne repart pas du début de la page.
  await expect(actualiser).toBeFocused();
  await expect(vue(page).getByRole("status").filter({ hasText: "Synthèse en cours…" })).toBeVisible();
  await expect(syntheses).toHaveCount(3);

  await passer(page, 1000);
  await expect(syntheses).toHaveCount(4);
  await expect(syntheses.nth(3).getByRole("heading", { level: 2 })).toHaveText("Revue de code et retour d’expérience");
  // La liste était restée sur la plus récente : elle suit la nouvelle, en entier à l'écran.
  await expect(syntheses.nth(3)).toBeInViewport({ ratio: 0.9 });
  await expect(syntheses.nth(3).getByRole("heading", { level: 2 })).toBeInViewport({ ratio: 1 });
  await expect(actualiser).toBeEnabled();
  await expect(actualiser).not.toHaveAttribute("aria-busy", "true");
  // La vue est ouverte : la nouvelle synthèse est lue, la barre latérale n'a pas de non-lu.
  await expect(ligne(page)).toHaveAccessibleName("Synthèse");
});

test("une synthèse arrive pendant qu'on en lit une ancienne : la liste ne bouge pas", async ({ page, depart }) => {
  await page.clock.install();
  const syntheses = await ouvrirSynthese(page, depart, "synthese", 3);
  await arreterLHorloge(page);
  await vue(page).getByRole("button", { name: "Actualiser" }).click();
  // Remontée à la première synthèse, à la molette : le focus n'entre pas dans la liste.
  await liste(page).evaluate((el) => (el.scrollTop = 0));
  await expect(syntheses.nth(0).getByRole("heading", { level: 2 })).toBeInViewport({ ratio: 1 });
  expect(await liste(page).evaluate((el) => el.contains(document.activeElement))).toBe(false);

  await passer(page, 1000);
  await expect(syntheses).toHaveCount(4);
  expect(await defilement(page)).toBe(0);
  await expect(syntheses.nth(0).getByRole("heading", { level: 2 })).toBeInViewport({ ratio: 1 });

  // Elle est lue, la vue étant ouverte : un bouton dit qu'elle attend plus bas, et y mène.
  await expect(ligne(page)).toHaveAccessibleName("Synthèse");
  const nouvelles = vue(page).getByRole("button", { name: "1 nouvelle synthèse" });
  await expect(nouvelles).toBeVisible();
  await nouvelles.click();
  await expect(syntheses.nth(3).getByRole("heading", { level: 2 })).toBeInViewport({ ratio: 1 });
  await expect(nouvelles).toHaveCount(0);
  // À la souris, le focus reste hors de la liste : la synthèse suivante sera suivie.
  await expect(syntheses.nth(3)).not.toBeFocused();
});

test("une synthèse arrivée plus bas : au clavier, « 1 nouvelle synthèse » y mène le focus", async ({ page, depart }) => {
  await page.clock.install();
  const syntheses = await ouvrirSynthese(page, depart, "synthese", 3);
  await arreterLHorloge(page);
  await vue(page).getByRole("button", { name: "Actualiser" }).click();
  await liste(page).evaluate((el) => (el.scrollTop = 0));
  await expect(syntheses.nth(0).getByRole("heading", { level: 2 })).toBeInViewport({ ratio: 1 });
  await passer(page, 1000);
  await expect(syntheses).toHaveCount(4);

  const nouvelles = vue(page).getByRole("button", { name: "1 nouvelle synthèse" });
  await nouvelles.focus();
  await page.keyboard.press("Enter");
  // Le bouton disparaît avec le saut : son focus passe à la synthèse, qui se lit depuis son titre.
  await expect(nouvelles).toHaveCount(0);
  await expect(syntheses.nth(3)).toBeFocused();
  await expect(syntheses.nth(3).getByRole("heading", { level: 2 })).toBeInViewport({ ratio: 1 });
});

test("une synthèse arrivée plus bas : descendre jusqu'à elle retire le bouton", async ({ page, depart }) => {
  await page.clock.install();
  const syntheses = await ouvrirSynthese(page, depart, "synthese", 3);
  await arreterLHorloge(page);
  await vue(page).getByRole("button", { name: "Actualiser" }).click();
  await liste(page).evaluate((el) => (el.scrollTop = 0));
  await expect(syntheses.nth(0).getByRole("heading", { level: 2 })).toBeInViewport({ ratio: 1 });
  await passer(page, 1000);
  await expect(syntheses).toHaveCount(4);
  const nouvelles = vue(page).getByRole("button", { name: "1 nouvelle synthèse" });
  await expect(nouvelles).toBeVisible();

  await liste(page).evaluate((el) => (el.scrollTop = el.scrollHeight));
  await expect(syntheses.nth(3).getByRole("heading", { level: 2 })).toBeInViewport();
  await expect(nouvelles).toHaveCount(0);
});

test("une synthèse arrivée plus bas : le bouton part quand son titre est entier à l'écran, pas avant", async ({
  page,
  depart,
}) => {
  await page.clock.install();
  const syntheses = await ouvrirSynthese(page, depart, "synthese", 3);
  await arreterLHorloge(page);
  await vue(page).getByRole("button", { name: "Actualiser" }).click();
  await liste(page).evaluate((el) => (el.scrollTop = 0));
  await expect(syntheses.nth(0).getByRole("heading", { level: 2 })).toBeInViewport({ ratio: 1 });
  await passer(page, 1000);
  await expect(syntheses).toHaveCount(4);
  const nouvelles = vue(page).getByRole("button", { name: "1 nouvelle synthèse" });
  await expect(nouvelles).toBeVisible();
  const titre = syntheses.nth(3).getByRole("heading", { level: 2 });

  /** Défile pour que le bas du titre de la synthèse arrivée soit `ecart` px sous le bas de la liste. */
  const poser = (ecart: number) =>
    liste(page).evaluate((el, ecart) => {
      const bas = el.querySelector("article:last-of-type h2")!.getBoundingClientRect().bottom;
      el.scrollTop += bas - el.getBoundingClientRect().bottom - ecart;
    }, ecart);
  // Le titre coupé de 2 px : la synthèse n'est pas vue, le bouton reste.
  await poser(2);
  await expect(titre).toBeInViewport();
  await expect(titre).not.toBeInViewport({ ratio: 1 });
  await page.waitForTimeout(200);
  await expect(nouvelles).toBeVisible();
  // Le titre entier, 2 px au-dessus du bas, la fin de la synthèse encore cachée : vue, le bouton part.
  await poser(-2);
  await expect(titre).toBeInViewport({ ratio: 1 });
  await expect(syntheses.nth(3)).not.toBeInViewport({ ratio: 1 });
  await expect(nouvelles).toHaveCount(0);
});

test("après le saut au clavier, la synthèse suivante ne fait pas bouger la liste : le bouton la signale", async ({
  page,
  depart,
}) => {
  await page.clock.install();
  const syntheses = await ouvrirSynthese(page, depart, "synthese", 3);
  await arreterLHorloge(page);
  const actualiser = vue(page).getByRole("button", { name: "Actualiser" });
  await actualiser.click();
  await liste(page).evaluate((el) => (el.scrollTop = 0));
  await expect(syntheses.nth(0).getByRole("heading", { level: 2 })).toBeInViewport({ ratio: 1 });
  await passer(page, 1000);
  await expect(syntheses).toHaveCount(4);
  const nouvelles = vue(page).getByRole("button", { name: /nouvelles? synthèses?/ });
  await nouvelles.focus();
  await page.keyboard.press("Enter");
  await expect(syntheses.nth(3)).toBeFocused();
  await expect(syntheses.nth(3).getByRole("heading", { level: 2 })).toBeInViewport({ ratio: 1 });

  // La synthèse suivante, sans geste qui déplace le focus (comme celles du rythme) : le lecteur
  // clavier est dans la 4ᵉ, la liste ne bouge pas sous lui.
  const avant = await defilement(page);
  await actualiser.evaluate((bouton) => (bouton as HTMLButtonElement).click());
  await passer(page, 1000);
  await expect(syntheses).toHaveCount(5);
  await expect(syntheses.nth(3)).toBeFocused();
  await expect(nouvelles).toHaveText("1 nouvelle synthèse");
  expect(await defilement(page)).toBe(avant);
});

test("une synthèse arrive, le focus sur une source : il reste à l'écran", async ({ page, depart }) => {
  await page.clock.install();
  const syntheses = await ouvrirSynthese(page, depart, "synthese", 3);
  await arreterLHorloge(page);
  await vue(page).getByRole("button", { name: "Actualiser" }).click();
  // La première source de la synthèse la plus récente : la liste reste où la vue l'a posée, ou plus bas.
  const source = syntheses.nth(2).getByRole("button").first();
  await source.focus();
  await expect(source).toBeInViewport({ ratio: 1 });
  const avant = await defilement(page);

  await passer(page, 1000);
  await expect(syntheses).toHaveCount(4);
  expect(await defilement(page)).toBe(avant);
  await expect(source).toBeFocused();
  await expect(source).toBeInViewport({ ratio: 1 });
  // La liste était au bas : la synthèse arrivée n'en montre que le bord, sans son titre. Le bouton la signale.
  await expect(syntheses.nth(3).getByRole("heading", { level: 2 })).not.toBeInViewport();
  await expect(vue(page).getByRole("button", { name: "1 nouvelle synthèse" })).toBeVisible();
});

test("un clic dans le texte d'une synthèse : la suivante qui arrive est suivie", async ({ page, depart }) => {
  await page.clock.install();
  const syntheses = await ouvrirSynthese(page, depart, "synthese", 3);
  await arreterLHorloge(page);
  await vue(page).getByRole("button", { name: "Actualiser" }).click();
  // Un clic de lecture dans son titre : la synthèse prend le focus, sans qu'on y lise au clavier.
  await syntheses.nth(2).getByRole("heading", { level: 2 }).click();
  await expect(syntheses.nth(2)).toBeFocused();

  await passer(page, 1000);
  await expect(syntheses).toHaveCount(4);
  await expect(syntheses.nth(3).getByRole("heading", { level: 2 })).toBeInViewport({ ratio: 1 });
});

test("le bandeau de mise à jour fermé, la liste a grandi : la synthèse qui arrive est suivie", async ({ page, depart }) => {
  await page.clock.install();
  const syntheses = await ouvrirSynthese(page, depart, "synthese&mise-a-jour", 3);
  const bandeau = page.locator("main .banner").filter({ hasText: "Alpaga 9.9.0" });
  await expect(bandeau).toBeVisible();
  const hauteur = await liste(page).evaluate((el) => el.clientHeight);
  // « Plus tard » retire le bandeau : la liste gagne sa hauteur, et sa fin remonte sans qu'on ait défilé.
  await bandeau.getByRole("button", { name: "Plus tard" }).click();
  await expect(bandeau).toHaveCount(0);
  await expect.poll(() => liste(page).evaluate((el) => el.clientHeight)).toBeGreaterThan(hauteur);

  await arreterLHorloge(page);
  await vue(page).getByRole("button", { name: "Actualiser" }).click();
  await passer(page, 1000);
  await expect(syntheses).toHaveCount(4);
  // Lue, puisque la vue est ouverte : encore faut-il qu'elle soit à l'écran.
  await expect(syntheses.nth(3).getByRole("heading", { level: 2 })).toBeInViewport({ ratio: 1 });
  await expect(ligne(page)).toHaveAccessibleName("Synthèse");
});

test("la fenêtre agrandie, la liste a grandi : la synthèse qui arrive est suivie", async ({ page, depart }) => {
  await page.setViewportSize({ width: 1280, height: 760 });
  await page.clock.install();
  const syntheses = await ouvrirSynthese(page, depart, "synthese", 3);
  const hauteur = await liste(page).evaluate((el) => el.clientHeight);
  await page.setViewportSize({ width: 1280, height: 980 });
  await expect.poll(() => liste(page).evaluate((el) => el.clientHeight)).toBeGreaterThan(hauteur);

  await arreterLHorloge(page);
  await vue(page).getByRole("button", { name: "Actualiser" }).click();
  await passer(page, 1000);
  await expect(syntheses).toHaveCount(4);
  await expect(syntheses.nth(3).getByRole("heading", { level: 2 })).toBeInViewport({ ratio: 1 });
});

test.describe("fenêtre de 1280 × 3400, où tout tient", () => {
  test.use({ viewport: { width: 1280, height: 3400 } });

  test("la synthèse qui arrive se voit déjà : pas de bouton, que la liste suive ou que le focus y soit", async ({
    page,
    depart,
  }) => {
    await page.clock.install();
    const syntheses = await ouvrirSynthese(page, depart, "synthese", 3);
    const actualiser = vue(page).getByRole("button", { name: "Actualiser" });
    const nouvelles = vue(page).getByRole("button", { name: /nouvelles? synthèses?/ });
    expect(await liste(page).evaluate((el) => el.scrollHeight <= el.clientHeight)).toBe(true);

    // La liste suit, sans défilement possible : la vue la pose sans qu'elle bouge.
    await arreterLHorloge(page);
    await actualiser.click();
    await passer(page, 1000);
    await expect(syntheses).toHaveCount(4);
    await expect(syntheses.nth(3)).toBeInViewport();
    await expect(nouvelles).toHaveCount(0);

    // Le focus sur une source : la liste ne suit pas, mais la synthèse arrivée est à l'écran.
    await actualiser.click();
    await syntheses.nth(0).getByRole("button").first().focus();
    await passer(page, 1000);
    await expect(syntheses).toHaveCount(5);
    await expect(syntheses.nth(4).getByRole("heading", { level: 2 })).toBeInViewport({ ratio: 1 });
    await expect(nouvelles).toHaveCount(0);
  });
});

test.describe("fenêtre de 1280 × 480", () => {
  test.use({ viewport: { width: 1280, height: 480 } });

  test("la plus récente dépasse la liste : la synthèse qui arrive est suivie", async ({ page, depart }) => {
    await page.clock.install();
    const syntheses = await ouvrirSynthese(page, depart, "synthese", 3);
    // La vue a posé la liste sur le titre de la plus récente, dont la fin reste sous l'écran :
    // la liste n'est pas au bas de son défilement.
    await expect(syntheses.nth(2).getByRole("heading", { level: 2 })).toBeInViewport({ ratio: 1 });
    const hauteur = await liste(page).evaluate((el) => el.clientHeight);
    const recente = await syntheses.nth(2).evaluate((el) => el.getBoundingClientRect().height);
    expect(recente).toBeGreaterThan(hauteur);

    await arreterLHorloge(page);
    await vue(page).getByRole("button", { name: "Actualiser" }).click();
    await passer(page, 1000);
    await expect(syntheses).toHaveCount(4);
    await expect(syntheses.nth(3).getByRole("heading", { level: 2 })).toBeInViewport({ ratio: 1 });
  });

  test("une synthèse arrivée plus bas : la fenêtre agrandie la découvre, le bouton part", async ({ page, depart }) => {
    await page.clock.install();
    const syntheses = await ouvrirSynthese(page, depart, "synthese", 3);
    await arreterLHorloge(page);
    await vue(page).getByRole("button", { name: "Actualiser" }).click();
    await liste(page).evaluate((el) => (el.scrollTop = 0));
    await expect(syntheses.nth(0).getByRole("heading", { level: 2 })).toBeInViewport({ ratio: 1 });
    await passer(page, 1000);
    await expect(syntheses).toHaveCount(4);
    const nouvelles = vue(page).getByRole("button", { name: "1 nouvelle synthèse" });
    await expect(nouvelles).toBeVisible();

    // Sans défilement : la liste grandit avec la fenêtre, jusqu'à montrer la synthèse arrivée.
    await page.setViewportSize({ width: 1280, height: 3400 });
    await expect(syntheses.nth(3).getByRole("heading", { level: 2 })).toBeInViewport({ ratio: 1 });
    expect(await defilement(page)).toBe(0);
    await expect(nouvelles).toHaveCount(0);
  });
});

test("la vue laissée ouverte passe minuit : au premier état reçu du moteur, les synthèses de la veille disent « Hier »", async ({
  page,
  depart,
}) => {
  const soir = new Date();
  soir.setHours(23, 50, 0, 0);
  await page.clock.install({ time: soir });
  const syntheses = await ouvrirSynthese(page, depart, "synthese", 3);
  const dates = syntheses.locator(".card-where time");
  await expect(dates).toHaveText(["Aujourd’hui à 08:35", "Aujourd’hui à 10:15", "Aujourd’hui à 11:45"]);

  // Vingt minutes plus tard, il est 00:10 : minuit seul ne redessine rien, l'état du moteur si.
  // « Actualiser » en fait arriver un, avec une synthèse datée du nouveau jour.
  await page.clock.fastForward("20:00");
  await page.clock.pauseAt(new Date(soir.getTime() + 21 * 60_000));
  await vue(page).getByRole("button", { name: "Actualiser" }).click();
  await passer(page, 1000);
  await expect(syntheses).toHaveCount(4);
  await expect(dates).toHaveText(["Hier à 08:35", "Hier à 10:15", "Hier à 11:45", "Aujourd’hui à 00:11"]);
});

test("fenêtre en arrière-plan : la synthèse qui arrive reste non lue jusqu'au retour", async ({ page, depart }) => {
  await page.clock.install();
  const syntheses = await ouvrirSynthese(page, depart, "synthese", 3);
  await expect(ligne(page)).toHaveAccessibleName("Synthèse");
  await arreterLHorloge(page);
  await vue(page).getByRole("button", { name: "Actualiser" }).click();
  // L'agent passe à une autre application pendant l'exécution.
  await page.evaluate(() => {
    document.hasFocus = () => false;
  });
  await passer(page, 1000);
  await expect(syntheses).toHaveCount(4);
  await expect(ligne(page)).toHaveAccessibleName("Synthèse, 1 synthèse non lue");

  await page.evaluate(() => {
    document.hasFocus = () => true;
    window.dispatchEvent(new Event("focus"));
  });
  await expect(ligne(page)).toHaveAccessibleName("Synthèse");
});

test("la dernière exécution a échoué : l'erreur est annoncée, les synthèses restent", async ({ page, depart }) => {
  const syntheses = await ouvrirSynthese(page, depart, "synthese-erreur", 3);
  await expect(vue(page).getByRole("alert")).toHaveText("La dernière synthèse a échoué : le service de synthèse ne répond pas.");
  // Dite une fois, dans la zone d'alerte seulement.
  await expect(vue(page).getByRole("status").filter({ hasText: "échoué" })).toHaveCount(0);

  // « Actualiser » échoue à son tour : son erreur remplace la précédente, rien d'autre ne bouge.
  await vue(page).getByRole("button", { name: "Actualiser" }).click();
  await expect(vue(page).getByRole("alert")).toHaveText(
    "La dernière synthèse a échoué : le service de synthèse a refusé la demande.",
  );
  await expect(syntheses).toHaveCount(3);
  await expect(vue(page).getByRole("button", { name: "Actualiser" })).toBeEnabled();
});

test("aucune synthèse : la vue le dit, avec la dernière vérification", async ({ page, depart }) => {
  await ouvrirDemo(page, avec(depart, "synthese-vide"));
  await expect(ligne(page)).toHaveAccessibleName("Synthèse");
  await ligne(page).click();
  await expect(vue(page)).toContainText("Aucune synthèse pour l’instant.");
  await expect(vue(page).getByRole("article")).toHaveCount(0);
  await expect(vue(page).getByRole("status").filter({ hasText: "Dernière vérification" })).toHaveText(
    "Dernière vérification à 11:45, rien à signaler.",
  );
});

test("sans drapeau, la Synthèse n'est pas activée : pas de ligne dans la barre latérale", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const canaux = page.getByRole("navigation", { name: "Canaux" });
  await expect(canaux.getByRole("button", { name: "Fils de discussion" })).toBeVisible();
  await expect(canaux.getByRole("button", { name: /Synthèse/ })).toHaveCount(0);

  // « Fils de discussion » change la vue, comme avant : page courante, jamais bouton bascule.
  const fils = canaux.getByRole("button", { name: /^Fils de discussion/ });
  await expect(fils).not.toHaveAttribute("aria-pressed");
  await fils.click();
  await expect(fils).toHaveAttribute("aria-current", "page");
  await expect(fils).not.toHaveAttribute("aria-pressed");
  // Les autres lignes ouvrent le panneau de droite : boutons bascule.
  await expect(canaux.getByRole("button", { name: "Enregistrés" })).toHaveAttribute("aria-pressed", "false");
});

test.describe("texte venu d'un modèle ou d'un autre compte", () => {
  const PIEGE_TITRE = "Titre <b>piégé</b>";
  const PIEGE_TEXTE = `<img src=x onerror="document.title='piege'"> https://exemple.invalid/piege [clic](javascript:document.title='piege') **gras** <a href="https://exemple.invalid">lien</a>`;

  test("balises, liens et Markdown restent du texte : rien ne s'exécute, rien ne se clique", async ({ page, depart }) => {
    const syntheses = await ouvrirSynthese(page, depart, "synthese-hostile", 2);
    const premiere = syntheses.nth(0);
    await expect(premiere.getByRole("heading", { level: 2 })).toContainText(PIEGE_TITRE);
    await expect(premiere.getByRole("heading", { level: 2 })).toHaveAttribute("dir", "auto");
    const titre = premiere.getByRole("heading", { level: 4 }).first();
    await expect(titre).toContainText(PIEGE_TITRE);
    await expect(titre).toHaveAttribute("dir", "auto");
    const resume = titre.locator("xpath=following-sibling::p[1]");
    await expect(resume).toHaveAttribute("dir", "auto");
    await expect(resume).toHaveText(PIEGE_TEXTE);
    await expect(resume.locator("*")).toHaveCount(0);
    // L'extrait et le nom de l'auteur aussi : la balise se lit, elle n'existe pas.
    const source = premiere.getByRole("listitem").first();
    await expect(source).toContainText('<img src=x onerror="document.title=\'piege\'">');
    await expect(source).toContainText(PIEGE_TITRE);
    // Le nom de l'auteur commence par U+202E : isolé, il n'inverse pas la date ni l'extrait qui le suivent.
    await expect(source.locator("bdi")).toHaveText([`\u202e${PIEGE_TITRE}`]);
    await expect(vue(page).locator("a, img, b, strong, em, script, iframe")).toHaveCount(0);
    await expect(page).toHaveTitle("Synthèse – Alpaga");
  });

  test("titre invisible, importance inconnue, titre sans espace : rien ne disparaît ni ne déborde", async ({ page, depart }) => {
    const syntheses = await ouvrirSynthese(page, depart, "synthese-hostile", 2);
    // Un titre sans caractère visible ne nommerait ni le point, ni sa liste, ni la synthèse.
    await expect(syntheses.nth(0).getByRole("heading", { level: 4 })).toHaveText([/piégé/, "Sans titre", "Importance inconnue"]);
    await expect(syntheses.nth(0).getByRole("list", { name: "Messages d’origine : Sans titre" })).toHaveCount(1);
    await expect(vue(page).getByRole("article", { name: "Sans titre" })).toHaveCount(1);
    // Une importance que l'écran ne connaît pas se range dans « À savoir ».
    await expect(syntheses.nth(0).getByRole("heading", { level: 3 })).toHaveText(["À traiter", "Important", "À savoir"]);
    const inconnu = syntheses.nth(0).getByRole("heading", { level: 4, name: "Importance inconnue" });
    await expect(inconnu.locator("xpath=preceding-sibling::*|../preceding-sibling::h3").last()).toHaveText("À savoir");

    // Une adresse de 300 caractères sans espace est coupée dans sa carte.
    const long = syntheses.nth(1).getByRole("heading", { level: 4 });
    await expect(long).toContainText("https://exemple.invalid/aaaa");
    expect(await sansDebord(long)).toBe(true);
    // Le titre d'une synthèse aussi : 300 lettres sans espace passent à la ligne.
    const titre = syntheses.nth(0).getByRole("heading", { level: 2 });
    await expect(titre).toContainText("w".repeat(300));
    expect(await sansDebord(titre)).toBe(true);
    expect(await sansDebord(liste(page))).toBe(true);
    expect(await sansNom(vue(page))).toEqual([]);
    expect(await listesMalFormees(page)).toEqual([]);
  });

  test("canal quitté : la source garde son nom et ne se clique pas ; son extrait est borné", async ({ page, depart }) => {
    const syntheses = await ouvrirSynthese(page, depart, "synthese-hostile", 2);
    const source = syntheses.nth(1).getByRole("listitem");
    await expect(source).toHaveCount(1);
    // Le nom noté avec la source commence par U+202E et porte une balise : isolé, il n'inverse
    // pas « Canal quitté », et la balise se lit.
    await expect(source.locator(".result-where")).toHaveText("\u202eancien-projet <b>piégé</b> · Canal quitté");
    await expect(source.locator(".result-where bdi")).toHaveText("\u202eancien-projet <b>piégé</b>");
    await expect(source).toContainText("Karim Benali");
    await expect(syntheses.nth(1).getByRole("button")).toHaveCount(0);
    // 60 000 caractères reçus, 500 gardés.
    const extrait = (await source.locator(".result-text").textContent()) ?? "";
    expect(extrait.length).toBeGreaterThan(100);
    expect(extrait.length).toBeLessThanOrEqual(501);
    // Un clic sur la ligne ne quitte pas la Synthèse.
    await source.click();
    await expect(vue(page)).toBeVisible();
    await expect(syntheses).toHaveCount(2);
    // Les sources des canaux connus restent des boutons.
    await expect(syntheses.nth(0).getByRole("listitem").first().getByRole("button")).toHaveCount(1);
  });

  test("une page d'erreur entière : le bandeau la coupe, les synthèses restent à l'écran", async ({ page, depart }) => {
    const syntheses = await ouvrirSynthese(page, depart, "synthese-hostile", 2);
    const alerte = vue(page).getByRole("alert");
    await expect(alerte).toContainText("La dernière synthèse a échoué : <html><body><h1>502</h1>xxx");
    const texte = (await alerte.textContent()) ?? "";
    expect(texte.length).toBeLessThan(600);
    expect(texte.endsWith("…")).toBe(true);
    await expect(alerte.locator("h1")).toHaveCount(0);
    // Sans espace où couper, le texte passe à la ligne dans le bandeau au lieu d'en sortir.
    expect(await sansDebord(alerte.locator(".banner"))).toBe(true);
    await expect(syntheses.nth(1).getByRole("heading", { level: 2 })).toBeInViewport({ ratio: 1 });
  });
});

test("au survol, une synthèse ne prend pas le bord d'une carte cliquable", async ({ page, depart }) => {
  const syntheses = await ouvrirSynthese(page, depart, "synthese", 3);
  const bord = (el: Locator) => el.evaluate((e) => getComputedStyle(e).borderTopColor);
  // La deuxième n'est pas « Nouvelle » : son bord est celui d'une carte au repos.
  const synthese = syntheses.nth(1);
  await synthese.scrollIntoViewIfNeeded();
  await page.mouse.move(0, 0);
  const auRepos = await bord(synthese);
  await synthese.getByRole("heading", { level: 3 }).first().hover();
  expect(await bord(synthese)).toBe(auRepos);

  // La carte d'un fil, elle, est un bouton : elle garde son survol.
  await page.getByRole("navigation", { name: "Canaux" }).getByRole("button", { name: /^Fils de discussion/ }).click();
  await page.getByRole("button", { name: "Tous les fils" }).click();
  const fil = page.locator("main .cards button.card:not(.fresh)").first();
  await expect(fil).toBeVisible();
  await page.mouse.move(0, 0);
  const filAuRepos = await bord(fil);
  // La liste des fils peut se redessiner sous le pointeur : le survol est refait jusqu'à être vu.
  await expect
    .poll(async () => {
      await fil.hover();
      return bord(fil);
    })
    .not.toBe(filAuRepos);
});

test("au survol, une carte « Nouvelles réponses » d'un fil garde son bord", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await page.getByRole("navigation", { name: "Canaux" }).getByRole("button", { name: /^Fils de discussion/ }).click();
  await page.getByRole("button", { name: "Tous les fils" }).click();
  const nouvelle = page.locator("main .cards button.card.fresh").first();
  const autre = page.locator("main .cards button.card:not(.fresh)").first();
  await expect(nouvelle).toBeVisible();
  await expect(autre).toBeVisible();
  const bord = (el: Locator) => el.evaluate((e) => getComputedStyle(e).borderTopColor);
  await page.mouse.move(0, 0);
  const auRepos = await bord(nouvelle);
  // La liste des fils peut se redessiner sous le pointeur : le survol est refait jusqu'à être vu.
  await expect
    .poll(async () => {
      await autre.hover();
      return autre.evaluate((e) => e.matches(":hover"));
    })
    .toBe(true);
  const autreSurvolee = await bord(autre);
  await expect
    .poll(async () => {
      await nouvelle.hover();
      return nouvelle.evaluate((e) => e.matches(":hover"));
    })
    .toBe(true);
  // Son bord est celui de « Nouvelles réponses », pas celui du survol des autres cartes.
  expect(await bord(nouvelle)).toBe(auRepos);
  expect(auRepos).not.toBe(autreSurvolee);
});

for (const theme of ["light", "dark"] as const) {
  test.describe(theme === "light" ? "thème clair" : "thème sombre", () => {
    test.use({ colorScheme: theme });

    test("au clavier, chaque arrêt de la vue se voit (RGAA 10.7)", async ({ page, depart, suivant, precedent }) => {
      await ouvrirSynthese(page, depart, "synthese", 3);
      await expect(page.locator("html")).toHaveAttribute("data-theme", theme);
      await depuisLeDebut(page, precedent);
      const { arrets, boucle } = await parcours(page, suivant);
      expect(boucle, "Tab revient sur un élément déjà atteint avant de sortir de la page").toBe(false);
      // « Actualiser » et les neuf sources des trois synthèses sont atteints.
      expect(arrets.map((a) => a.quoi)).toContain("button « Actualiser »");
      const sources = await page.evaluate(
        () => (window as unknown as { __arrets: HTMLElement[] }).__arrets.filter((el) => el.closest("main .cards")).length,
      );
      expect(sources).toBe(9);
      expect(arrets.filter((a) => !a.visible).map((a) => a.quoi), "arrêts qui ne se voient pas").toEqual([]);
      expect(await focusSansIndication(page), "arrêts dont l'aspect ne change pas avec le focus").toEqual([]);
    });
  });
}

test.describe("fenêtre de 320 px", () => {
  test.use({ viewport: { width: 320, height: 800 } });

  test("la vue tient dans l'écran, sans défilement horizontal (RGAA 10.11)", async ({ page, depart }) => {
    await ouvrirDemo(page, avec(depart, "synthese"));
    // À cette largeur, la colonne des canaux est un tiroir.
    await page.getByRole("button", { name: "Liste des canaux", exact: true }).click();
    await ligne(page).click();
    await expect(vue(page).getByRole("article")).toHaveCount(3);
    const releve = await page.evaluate(() => {
      const largeur = document.documentElement.clientWidth;
      const sortis = [...document.querySelectorAll("main button, main a[href], main [tabindex='0']")]
        .filter((el) => {
          const r = el.getBoundingClientRect();
          const visible = r.width > 0 && r.height > 0 && getComputedStyle(el).visibility === "visible";
          return visible && !el.closest("[inert]") && (r.right > largeur + 1 || r.left < -1);
        })
        .map((el) => (el.getAttribute("aria-label") || el.textContent || "").trim().slice(0, 40));
      const cartes = document.querySelector("main .cards")!;
      return { defilement: document.documentElement.scrollWidth > largeur, sortis, cartes: cartes.scrollWidth > cartes.clientWidth };
    });
    expect(releve.sortis, "contrôles hors de l'écran").toEqual([]);
    expect(releve.defilement, "défilement horizontal de la page").toBe(false);
    expect(releve.cartes, "défilement horizontal de la liste").toBe(false);
  });
});
