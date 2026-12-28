// Visio en un clic (#840), en mode démo : la commande /visio et le bouton « Lancer une réunion Visio »
// posent dans la conversation le lien d'une nouvelle salle Visio, trois lettres, quatre, trois.
// Le lien vaut clé d'accès : son tirage vient de crypto.getRandomValues, ce que l'essai vérifie
// en imposant les octets tirés.
// Épinglés en retard (#1382) : la fenêtre s'ouvre avant que le moteur ait fini de lire les épinglés
// du canal, où se trouve sa salle Visio. Il envoie d'abord une liste vide, à la lecture inachevée,
// sans attendre le serveur ; `?epingles-retardes` fait de même dans la démo, puis, à l'événement
// « epingles », rend la salle du canal sans son dernier épinglé, lecture encore inachevée, et toute
// la liste à « epingles-complets ». Sans événement, rien n'arrive : c'est la lecture refusée.
import type { Page } from "@playwright/test";
import { expect, guetter, ouvrirDemo, test } from "../outils";

const LIEN = /https:\/\/visio\.numerique\.gouv\.fr\/[a-z]{3}-[a-z]{4}-[a-z]{3}/;
const saisie = (page: Page) => page.getByRole("textbox", { name: /^Message dans / });
const dernier = (page: Page) => page.getByRole("main").locator(".msg[data-id]").last();
const boutonVisio = (page: Page) => page.getByRole("main").getByRole("button", { name: "Réunion Visio", exact: true });
const fenetreVisio = (page: Page) => page.getByRole("dialog", { name: "Réunion Visio du canal" });
const lancerUneReunion = (page: Page) => fenetreVisio(page).getByRole("button", { name: "Lancer une réunion Visio" });

const avec = (depart: string, param: string) => `${depart}${depart.includes("?") ? "&" : "?"}${param}`;
const rendreLesEpingles = (page: Page) => page.evaluate(() => window.dispatchEvent(new Event("epingles")));
const rendreTousLesEpingles = (page: Page) => page.evaluate(() => window.dispatchEvent(new Event("epingles-complets")));
/** La fenêtre cesse d'attendre les épinglés au bout de cinq secondes. */
const ATTENTE_DE_LA_FENETRE = { timeout: 10_000 };

async function ouvrirMigration(page: Page) {
  await page.getByRole("navigation", { name: "Canaux" }).getByRole("button", { name: /^migration-tchap(,|$)/ }).click();
  await expect(page.getByRole("heading", { level: 1, name: /migration-tchap/ })).toBeVisible();
}

/** Ce qu'a dit la fenêtre, dans l'ordre : son premier texte ne dure que jusqu'aux épinglés, ou un temps. */
const textesDeLaFenetre = (page: Page) => guetter(page.locator("body"), "[role=dialog]");
/** Ce que la région de l'app a dit à un lecteur d'écran, dans l'ordre. */
const textesDits = (page: Page) => guetter(page.locator(".live-region"));

/** Le lien de salle Visio du dernier message de la conversation. */
async function lienPose(page: Page) {
  await expect(dernier(page)).toContainText("Visio");
  await expect(dernier(page)).toContainText(LIEN);
  return LIEN.exec((await dernier(page).textContent()) ?? "")?.[0] ?? "";
}

test("/visio pose le lien d'une nouvelle salle, tirée par le générateur du système (#840)", async ({ page, depart }) => {
  // Le générateur du système, imposé : les octets 0, 1, 2… donnent les lettres a, b, c…
  await page.addInitScript(() => {
    crypto.getRandomValues = ((array: Uint8Array) => {
      array.forEach((_, index) => (array[index] = index));
      return array;
    }) as unknown as typeof crypto.getRandomValues;
  });
  await ouvrirDemo(page, depart);
  // Entrée choisit la commande dans la liste, puis l'envoie.
  await saisie(page).fill("/visio");
  await saisie(page).press("Enter");
  await expect(saisie(page)).toHaveValue("/visio ");
  await saisie(page).press("Enter");
  expect(await lienPose(page)).toBe("https://visio.numerique.gouv.fr/abc-defg-hij");
  await expect(saisie(page)).toHaveValue("");
});

test("« Lancer une réunion Visio », dans la fenêtre « Réunion Visio du canal » : un lien au bon format, différent à chaque fois (#840)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  const liens: string[] = [];
  for (let tour = 0; tour < 2; tour++) {
    await page.getByRole("main").getByRole("button", { name: "Réunion Visio", exact: true }).click();
    const fenetre = page.getByRole("dialog", { name: "Réunion Visio du canal" });
    const lancer = fenetre.getByRole("button", { name: "Lancer une réunion Visio" });
    await expect(lancer).toBeFocused();
    await lancer.click();
    await expect(fenetre).toBeHidden();
    await expect(page.getByRole("main").locator(".msg[data-id]").filter({ hasText: LIEN })).toHaveCount(tour + 1);
    liens.push(await lienPose(page));
  }
  expect(liens[0]).toMatch(LIEN);
  expect(liens[1]).not.toBe(liens[0]);
});

test("épinglés en retard et salle déjà associée : rien ne propose de lancer une salle tant qu’on ne sait pas ; la salle arrivée, un épinglé manquant encore, met fin à l’attente, laisse le focus au champ et se dit (#1382)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, avec(depart, "epingles-retardes"));
  await ouvrirMigration(page);
  const vus = await textesDeLaFenetre(page);
  const dits = await textesDits(page);
  await boutonVisio(page).click();
  await rendreLesEpingles(page);

  // La salle du canal se propose, sans « Lancer » ni recherche qui dure : un épinglé manque
  // encore, la salle est là. Le focus est resté au champ, où l’agent peut continuer : il n’est
  // pas passé à « Fermer » de lui-même.
  const fenetre = fenetreVisio(page);
  await expect(fenetre.getByRole("button", { name: "Rejoindre" })).toBeVisible();
  await expect(fenetre).toContainText("Salle mig-tcha-pdx");
  await expect(fenetre).not.toContainText("Recherche d’une salle Visio");
  // Ni le bouton, ni la carte, ni la phrase : rien ne propose de lancer une salle.
  await expect(fenetre).not.toContainText("lancer une réunion Visio");
  await expect(fenetre.getByRole("textbox", { name: "Lien de la salle Visio" })).toBeFocused();
  await expect(fenetre.getByRole("button", { name: "Fermer" })).not.toBeFocused();
  // La fenêtre a attendu : son résultat est dit à un lecteur d’écran (RGAA 7.5).
  await expect.poll(dits).toContain("Salle mig-tcha-pdx déjà associée à ce canal.");
  // La lecture finie ensuite : la fenêtre ne change pas.
  await rendreTousLesEpingles(page);
  await expect(fenetre.getByRole("button", { name: "Rejoindre" })).toBeVisible();
  await expect(fenetre.getByRole("textbox", { name: "Lien de la salle Visio" })).toBeFocused();

  // Avant les épinglés, la fenêtre cherchait la salle du canal : elle n’en proposait pas une nouvelle.
  const textes = await vus();
  expect(textes[0]).toContain("Recherche d’une salle Visio déjà associée…");
  expect(textes[0]).not.toContain("Lancer une réunion Visio");
});

test("« Lancer » avait le focus quand la salle arrive : « Rejoindre » le prend, pas « Fermer » (#1382)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, avec(depart, "epingles-retardes"));
  await ouvrirMigration(page);
  const dits = await textesDits(page);
  await boutonVisio(page).click();
  // Sans nouvelle des épinglés, la fenêtre finit par proposer de lancer une salle ; l’agent s’y met.
  await expect(lancerUneReunion(page)).toBeEnabled(ATTENTE_DE_LA_FENETRE);
  await lancerUneReunion(page).focus();
  await rendreLesEpingles(page);
  // La salle était là : « Lancer » disparaît, et le bouton qui prend sa place prend le focus.
  await expect(fenetreVisio(page).getByRole("button", { name: "Rejoindre" })).toBeFocused();
  // Après l’attente abandonnée, la salle qui arrive encore est une nouvelle : elle se dit.
  await expect.poll(dits).toContain("Salle mig-tcha-pdx déjà associée à ce canal.");
});

test("les épinglés n’arrivent jamais : au bout de cinq secondes, « Lancer une réunion Visio » se propose, se dit et répond au clavier ; on n’attend qu’une fois par canal (#1382)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, avec(depart, "epingles-retardes"));
  const vus = await textesDeLaFenetre(page);
  const dits = await textesDits(page);
  await boutonVisio(page).click();
  // L’attente dure : la recherche est dite, puis ce qu’il en est.
  await expect(lancerUneReunion(page)).toBeEnabled(ATTENTE_DE_LA_FENETRE);
  await lancerUneReunion(page).focus();
  await page.keyboard.press("Enter");
  await expect(fenetreVisio(page)).toBeHidden();
  await expect(page.getByRole("main").locator(".msg[data-id]").filter({ hasText: LIEN })).toHaveCount(1);
  expect(await lienPose(page)).toMatch(LIEN);

  // Avant cela, la fenêtre a cherché la salle du canal sans en proposer une nouvelle.
  const textes = await vus();
  expect(textes[0]).toContain("Recherche d’une salle Visio déjà associée…");
  expect(textes[0]).not.toContain("Lancer une réunion Visio");
  const dit = await dits();
  expect(dit[0]).toContain("Recherche d’une salle Visio déjà associée…");
  expect(dit.at(-1)).toContain(
    "Les messages épinglés de ce canal tardent à arriver. Vous pouvez lancer une réunion Visio.",
  );

  // Une fois par canal et par session : rouverte, la fenêtre ne cherche plus. Son texte est
  // relevé au fil de l’eau : une recherche qui n’aurait duré qu’un instant se verrait.
  const rouverte = await textesDeLaFenetre(page);
  await boutonVisio(page).click();
  await expect(lancerUneReunion(page)).toBeEnabled(ATTENTE_DE_LA_FENETRE);
  expect((await rouverte()).some((texte) => texte.includes("Recherche d’une salle Visio"))).toBe(false);
});
