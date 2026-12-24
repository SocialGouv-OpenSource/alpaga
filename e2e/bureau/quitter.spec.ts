// Quitter un canal (#604, #941) : toujours après une confirmation, qui dit comment y revenir
// et prévient le seul administrateur. Depuis le menu du canal, ou au clic droit dans la liste.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const canaux = (page: Page) => page.getByRole("navigation", { name: "Canaux" });
const rangee = (page: Page, nom: string) => canaux(page).getByRole("button", { name: new RegExp(`^${nom}(,|$)`) });

async function ouvrirCanal(page: Page, nom: string) {
  await rangee(page, nom).click();
  await expect(page.getByRole("heading", { level: 1, name: new RegExp(nom) })).toBeVisible();
}

/** « Quitter le canal… » dans le menu du canal ouvert. */
async function demanderAQuitter(page: Page) {
  await page.getByTitle("Gérer le canal").click();
  await page.getByRole("menuitem", { name: "Quitter le canal…" }).click();
  const fenetre = page.getByRole("alertdialog", { name: /^Quitter / });
  await expect(fenetre).toBeVisible();
  return fenetre;
}

const SEUL_ADMIN = "Vous êtes son seul administrateur";

test("canal ouvert à l'équipe : la confirmation dit comment revenir, le canal sort de la liste et se retrouve dans « Parcourir les canaux » (#941)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await ouvrirCanal(page, "café");
  const fenetre = await demanderAQuitter(page);
  await expect(fenetre).toHaveAccessibleName("Quitter #café ?");
  await expect(fenetre).toContainText(
    "Vous ne recevrez plus ses messages. Vous pourrez le rejoindre à nouveau depuis « Parcourir les canaux ».",
  );
  // Seul administrateur du canal dans la démo : le conseil est donné avant le départ.
  await expect(fenetre).toContainText(SEUL_ADMIN);
  // Le focus est sur « Annuler » : Entrée ne quitte pas le canal par mégarde.
  await expect(fenetre.getByRole("button", { name: "Annuler" })).toBeFocused();

  await fenetre.getByRole("button", { name: "Quitter le canal" }).click();
  await expect(fenetre).toBeHidden();
  await expect(rangee(page, "café")).toHaveCount(0);
  // Le canal quitté était ouvert : le bureau passe à un autre canal de l'équipe.
  await expect(page.getByRole("heading", { level: 1 })).not.toHaveText(/café/);
  await expect(page.getByRole("heading", { level: 1 })).toBeVisible();

  // Comme annoncé, il se rejoint depuis « Parcourir les canaux ».
  await page.getByRole("button", { name: "Parcourir les canaux", exact: true }).click();
  const quitte = page.getByRole("dialog", { name: "Parcourir les canaux" }).locator(".browse-row").filter({ hasText: "café" });
  await quitte.getByRole("button", { name: "Rejoindre" }).click();
  await expect(rangee(page, "café")).toBeVisible();
  await expect(page.getByRole("heading", { level: 1, name: /café/ })).toBeVisible();
});

test("« Annuler » et Échap gardent le canal (#941)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await ouvrirCanal(page, "café");
  let fenetre = await demanderAQuitter(page);
  await fenetre.getByRole("button", { name: "Annuler" }).click();
  await expect(fenetre).toBeHidden();
  await expect(rangee(page, "café")).toBeVisible();
  fenetre = await demanderAQuitter(page);
  await page.keyboard.press("Escape");
  await expect(fenetre).toBeHidden();
  await expect(rangee(page, "café")).toBeVisible();
  await expect(page.getByRole("heading", { level: 1, name: /café/ })).toBeVisible();
});

test("l'avertissement du seul administrateur arrive sans déplacer les boutons ; « Annuler » n'attend pas la vérification (#1115)", async ({
  page,
  depart,
}) => {
  await page.clock.install();
  await ouvrirDemo(page, depart);
  await ouvrirCanal(page, "café");
  // L'horloge de la page arrêtée : la vérification du rôle reste en cours tant qu'on ne l'avance pas.
  await page.clock.pauseAt(Date.now() + 60_000);
  let fenetre = await demanderAQuitter(page);
  const annuler = fenetre.getByRole("button", { name: "Annuler" });
  const quitter = fenetre.getByRole("button", { name: "Quitter le canal" });
  await expect(quitter).toBeDisabled();
  await expect(fenetre).not.toContainText(SEUL_ADMIN);
  const avant = [await annuler.boundingBox(), await quitter.boundingBox()];

  await page.clock.runFor(1_000);
  await expect(fenetre).toContainText(SEUL_ADMIN);
  await expect(quitter).toBeEnabled();
  expect([await annuler.boundingBox(), await quitter.boundingBox()]).toEqual(avant);
  await annuler.click();
  await expect(fenetre).toBeHidden();

  // Vérification encore en cours : « Annuler » répond déjà.
  fenetre = await demanderAQuitter(page);
  await expect(quitter).toBeDisabled();
  await annuler.click();
  await expect(fenetre).toBeHidden();
  await expect(rangee(page, "café")).toBeVisible();
});

test("canal sur invitation : il faudra une nouvelle invitation ; simple membre, pas de conseil sur le rôle (#941)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await ouvrirCanal(page, "incidents-prod");
  const invitation = await demanderAQuitter(page);
  await expect(invitation).toContainText(
    "Ce canal est sur invitation : pour y revenir, il faudra qu’un de ses membres vous invite à nouveau.",
  );
  await invitation.getByRole("button", { name: "Annuler" }).click();

  // Dans « annonces », la démo ne vous donne aucun rôle : rien à transmettre avant de partir.
  await ouvrirCanal(page, "annonces");
  const membre = await demanderAQuitter(page);
  const quitter = membre.getByRole("button", { name: "Quitter le canal" });
  // Le bouton attend la vérification du rôle : le conseil, s'il venait, serait déjà là.
  await expect(quitter).toBeEnabled();
  await expect(membre).not.toContainText(SEUL_ADMIN);
});

test("au clic droit dans la liste, sans ouvrir le canal : le canal ouvert reste ouvert (#941)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const ouvert = await page.getByRole("heading", { level: 1 }).innerText();
  await rangee(page, "café").click({ button: "right" });
  await page.getByRole("menu", { name: "Canal café" }).getByRole("menuitem", { name: "Quitter le canal…" }).click();
  const fenetre = page.getByRole("alertdialog", { name: "Quitter #café ?" });
  await fenetre.getByRole("button", { name: "Quitter le canal" }).click();
  await expect(fenetre).toBeHidden();
  await expect(rangee(page, "café")).toHaveCount(0);
  await expect(page.getByRole("heading", { level: 1 })).toHaveText(ouvert);
});

test("conversation privée : « Quitter la conversation », et comment écrire de nouveau (#941)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await rangee(page, "Karim Benali").click({ button: "right" });
  await page.getByRole("menu", { name: "Canal Karim Benali" }).getByRole("menuitem", { name: /^Quitter / }).click();
  const fenetre = page.getByRole("alertdialog", { name: "Quitter la conversation avec Karim Benali ?" });
  await expect(fenetre).toContainText("Vous ne recevrez plus ses messages, et elle sortira de votre liste.");
  await expect(fenetre).toContainText(
    "Karim Benali la garde. Pour écrire à nouveau, utilisez « Nouveau message » : une autre conversation commencera.",
  );
  await expect(fenetre).not.toContainText(SEUL_ADMIN);
  await fenetre.getByRole("button", { name: "Quitter la conversation" }).click();
  await expect(fenetre).toBeHidden();
  await expect(rangee(page, "Karim Benali")).toHaveCount(0);
});
