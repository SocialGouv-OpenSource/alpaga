// Visio en un clic (#840), en mode démo : la commande /visio et le bouton « Lancer une réunion Visio »
// posent dans la conversation le lien d'une nouvelle salle Visio, trois lettres, quatre, trois.
// Le lien vaut clé d'accès : son tirage vient de crypto.getRandomValues, ce que l'essai vérifie
// en imposant les octets tirés.
// Épinglés en retard (#1382) : la fenêtre s'ouvre avant que le moteur ait lu les épinglés du canal,
// où se trouve sa salle Visio. `?epingles-retardes` les retient jusqu'à l'événement « epingles »,
// qui peut ne jamais venir : c'est la lecture refusée.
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

async function ouvrirMigration(page: Page) {
  await page.getByRole("navigation", { name: "Canaux" }).getByRole("button", { name: /^migration-tchap(,|$)/ }).click();
  await expect(page.getByRole("heading", { level: 1, name: /migration-tchap/ })).toBeVisible();
}

/** Ce qu'a dit la fenêtre, dans l'ordre : son premier texte ne dure que jusqu'aux épinglés, ou un temps. */
const textesDeLaFenetre = (page: Page) => guetter(page.locator("body"), "[role=dialog]");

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

test("épinglés en retard et salle déjà associée : rien ne propose de lancer une salle tant qu’on ne sait pas, et leur arrivée laisse le focus au champ, pas à « Fermer » (#1382)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, avec(depart, "epingles-retardes"));
  await ouvrirMigration(page);
  const vus = await textesDeLaFenetre(page);
  await boutonVisio(page).click();
  await rendreLesEpingles(page);

  // La salle du canal se propose, sans « Lancer » ; le focus est resté au champ, où l’agent peut
  // continuer : il n’est pas passé à « Fermer » de lui-même.
  const fenetre = fenetreVisio(page);
  await expect(fenetre.getByRole("button", { name: "Rejoindre" })).toBeVisible();
  await expect(fenetre).toContainText("Salle mig-tcha-pdx");
  await expect(lancerUneReunion(page)).toHaveCount(0);
  await expect(fenetre.getByRole("textbox", { name: "Lien de la salle Visio" })).toBeFocused();
  await expect(fenetre.getByRole("button", { name: "Fermer" })).not.toBeFocused();

  // Avant les épinglés, la fenêtre cherchait la salle du canal : elle n’en proposait pas une nouvelle.
  const textes = await vus();
  expect(textes[0]).toContain("Recherche d’une salle Visio déjà associée à #migration-tchap");
  expect(textes[0]).not.toContain("Lancer une réunion Visio");
});

test("« Lancer » avait le focus quand la salle arrive : « Rejoindre » le prend, pas « Fermer » (#1382)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, avec(depart, "epingles-retardes"));
  await ouvrirMigration(page);
  await boutonVisio(page).click();
  // Sans nouvelle des épinglés, la fenêtre finit par proposer de lancer une salle ; l’agent s’y met.
  await expect(lancerUneReunion(page)).toBeEnabled();
  await lancerUneReunion(page).focus();
  await rendreLesEpingles(page);
  // La salle était là : « Lancer » disparaît, et le bouton qui prend sa place prend le focus.
  await expect(fenetreVisio(page).getByRole("button", { name: "Rejoindre" })).toBeFocused();
});

test("les épinglés n’arrivent jamais : au bout d’un temps, « Lancer une réunion Visio » se propose et répond au clavier (#1382)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, avec(depart, "epingles-retardes"));
  const vus = await textesDeLaFenetre(page);
  await boutonVisio(page).click();
  await expect(lancerUneReunion(page)).toBeEnabled();
  await lancerUneReunion(page).focus();
  await page.keyboard.press("Enter");
  await expect(fenetreVisio(page)).toBeHidden();
  await expect(page.getByRole("main").locator(".msg[data-id]").filter({ hasText: LIEN })).toHaveCount(1);
  expect(await lienPose(page)).toMatch(LIEN);

  // Avant cela, la fenêtre a cherché la salle du canal sans en proposer une nouvelle.
  const textes = await vus();
  expect(textes[0]).toContain("Recherche d’une salle Visio déjà associée");
  expect(textes[0]).not.toContain("Lancer une réunion Visio");
});
