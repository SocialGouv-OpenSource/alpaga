// Entrer dans un canal (#941) : « Parcourir les canaux » liste ceux de l'équipe que l'on peut
// rejoindre, et « Nouveau canal » en crée un avec les réglages de Tchap : ouvert à toute
// l'équipe ou sur invitation, ouvert ou non aux externes, ou forum (#1750).
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const canaux = (page: Page) => page.getByRole("navigation", { name: "Canaux" });

async function parcourir(page: Page) {
  await page.getByRole("button", { name: "Parcourir les canaux", exact: true }).click();
  const fenetre = page.getByRole("dialog", { name: "Parcourir les canaux" });
  await expect(fenetre.locator(".browse-row").first()).toBeVisible();
  return fenetre;
}

test("« Parcourir les canaux » : le filtre, « Rejoindre », puis le canal est ouvert et dans la liste (#941)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await expect(canaux(page).getByRole("button", { name: /^data-ia(,|$)/ })).toHaveCount(0);
  const fenetre = await parcourir(page);
  await expect(fenetre).toContainText("Direction du numérique · canaux ouverts à toute l’équipe");
  await expect(fenetre).toContainText("Les canaux sur invitation n’apparaissent pas ici.");
  const rangees = fenetre.locator(".browse-row");
  // Les canaux sur invitation de l'équipe (équipe-produit, incidents-prod) n'y sont pas.
  await expect(rangees.filter({ hasText: "équipe-produit" })).toHaveCount(0);
  // Un canal déjà rejoint s'ouvre ; un autre se rejoint.
  await expect(rangees.filter({ hasText: "café" }).getByRole("button")).toHaveText("Ouvrir");
  await expect(rangees.filter({ hasText: "accessibilité" }).getByRole("button")).toHaveText("Rejoindre");

  // Le filtre porte sur le nom et sur l'objet, sans les accents.
  const filtre = fenetre.getByRole("searchbox", { name: "Filtrer les canaux" });
  await expect(filtre).toBeFocused();
  await filtre.fill("securite");
  await expect(rangees).toHaveCount(1);
  await expect(rangees).toContainText("veille-sécurité");
  await filtre.fill("introuvable");
  await expect(fenetre.getByText("Aucun canal ne correspond.")).toBeVisible();
  await filtre.fill("projets data");
  await expect(rangees).toHaveCount(1);
  await expect(rangees).toContainText("data-ia");
  await expect(rangees).toContainText("23 membres · Projets data et IA de la direction");

  await rangees.getByRole("button", { name: "Rejoindre" }).click();
  await expect(fenetre).toBeHidden();
  await expect(page.getByRole("heading", { level: 1, name: /data-ia/ })).toBeVisible();
  await expect(canaux(page).getByRole("button", { name: /^data-ia(,|$)/ })).toBeVisible();

  // Rouvert, le canal rejoint compte un membre de plus, et ne se rejoint plus.
  const rouverte = await parcourir(page);
  const rejoint = rouverte.locator(".browse-row").filter({ hasText: "data-ia" });
  await expect(rejoint).toContainText("24 membres");
  await expect(rejoint.getByRole("button")).toHaveText("Ouvrir");
});

test("« Parcourir les canaux » : « Ouvrir » mène à un canal déjà rejoint (#941)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const fenetre = await parcourir(page);
  await fenetre.locator(".browse-row").filter({ hasText: "café" }).getByRole("button", { name: "Ouvrir" }).click();
  await expect(fenetre).toBeHidden();
  await expect(page.getByRole("heading", { level: 1, name: /café/ })).toBeVisible();
});

test("« Nouveau canal » sur invitation, ouvert aux externes : créé, ouvert, hors de « Parcourir les canaux » (#941)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await page.getByRole("button", { name: "Nouveau canal", exact: true }).click();
  const fenetre = page.getByRole("dialog", { name: "Nouveau canal" });
  await expect(fenetre).toContainText("Dans l’équipe Direction du numérique");
  const creer = fenetre.getByRole("button", { name: "Créer le canal" });
  // Sans nom, rien à créer.
  await expect(creer).toBeDisabled();
  await fenetre.getByRole("textbox", { name: "Nom", exact: true }).fill("refonte-intranet");
  await expect(creer).toBeEnabled();
  await fenetre.getByRole("textbox", { name: /^Objet/ }).fill("Chantier de refonte, avec le prestataire");
  // Par défaut : toute l'équipe, sans externes.
  await expect(fenetre.getByRole("radio", { name: /^Toute l’équipe/ })).toBeChecked();
  const externes = fenetre.getByRole("checkbox", { name: /^Autoriser les invités externes/ });
  await expect(externes).not.toBeChecked();
  await expect(fenetre).toContainText("Ce choix est définitif");
  await fenetre.getByRole("radio", { name: /^Sur invitation/ }).check();
  await externes.check();
  await creer.click();

  await expect(fenetre).toBeHidden();
  await expect(page.getByRole("heading", { level: 1, name: /refonte-intranet/ })).toBeVisible();
  const enTete = page.getByRole("main").locator("header");
  await expect(enTete).toContainText("Sur invitation · externes autorisés · chiffré");
  await expect(enTete).toContainText("Chantier de refonte, avec le prestataire");
  await expect(canaux(page).getByRole("button", { name: /^refonte-intranet(,|$)/ })).toBeVisible();

  // Sur invitation : les autres membres de l'équipe ne le trouvent pas.
  const liste = await parcourir(page);
  await expect(liste.locator(".browse-row").filter({ hasText: "refonte-intranet" })).toHaveCount(0);
});

test("« Nouveau canal » ouvert à toute l'équipe : il est dans « Parcourir les canaux » ; « Annuler » ne crée rien (#941)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  const nouveau = page.getByRole("button", { name: "Nouveau canal", exact: true });
  await nouveau.click();
  const fenetre = page.getByRole("dialog", { name: "Nouveau canal" });
  await fenetre.getByRole("textbox", { name: "Nom", exact: true }).fill("abandonné");
  await fenetre.getByRole("button", { name: "Annuler" }).click();
  await expect(fenetre).toBeHidden();
  await expect(canaux(page).getByRole("button", { name: /^abandonné(,|$)/ })).toHaveCount(0);

  await nouveau.click();
  // Le nom abandonné n'est pas resté dans le champ.
  await expect(fenetre.getByRole("textbox", { name: "Nom", exact: true })).toHaveValue("");
  await fenetre.getByRole("textbox", { name: "Nom", exact: true }).fill("entraide-bureautique");
  await fenetre.getByRole("button", { name: "Créer le canal" }).click();
  await expect(fenetre).toBeHidden();
  await expect(page.getByRole("heading", { level: 1, name: /entraide-bureautique/ })).toBeVisible();
  const enTete = page.getByRole("main").locator("header");
  await expect(enTete).toContainText("Toute l’équipe · chiffré");
  await expect(enTete).toContainText("Aucun objet défini");

  const liste = await parcourir(page);
  const rangee = liste.locator(".browse-row").filter({ hasText: "entraide-bureautique" });
  await expect(rangee).toContainText("1 membre");
  await expect(rangee.getByRole("button")).toHaveText("Ouvrir");
});

test("« Nouveau canal », « Forum » : la fenêtre dit qu'il est public et non chiffré ; créé, il est dans l'équipe (#1750)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await page.getByRole("button", { name: "Nouveau canal", exact: true }).click();
  const fenetre = page.getByRole("dialog", { name: "Nouveau canal" });
  await fenetre.getByRole("textbox", { name: "Nom", exact: true }).fill("entraide-tableurs");
  await fenetre.getByRole("radio", { name: /^Forum/ }).check();
  await expect(fenetre).toContainText("Tous les agents de Tchap peuvent le trouver et le rejoindre sans invitation. Il n’est pas chiffré.");
  await expect(fenetre).toContainText("N’y écrivez rien de confidentiel");
  await expect(fenetre.getByRole("checkbox", { name: /^Autoriser les invités externes/ })).toHaveCount(0);
  await fenetre.getByRole("button", { name: "Créer le forum" }).click();

  await expect(fenetre).toBeHidden();
  await expect(page.getByRole("heading", { level: 1, name: /entraide-tableurs/ })).toBeVisible();
  await expect(page.getByRole("main").locator("header")).toContainText("Forum public · non chiffré");
  await expect(canaux(page).getByRole("button", { name: /^entraide-tableurs(,|$)/ })).toBeVisible();
  const liste = await parcourir(page);
  await expect(liste.locator(".browse-row").filter({ hasText: "entraide-tableurs" })).toHaveCount(1);
});

test("« Nouveau canal » dans une équipe où l'on n'est pas administrateur : la raison est dite, rien ne se crée (#941)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await page.getByRole("navigation", { name: "Équipes" }).getByRole("button", { name: /^Communauté dev/ }).click();
  await expect(canaux(page).getByRole("button", { name: /^dev-général(,|$)/ })).toBeVisible();
  await page.getByRole("button", { name: "Nouveau canal", exact: true }).click();
  const fenetre = page.getByRole("dialog", { name: "Nouveau canal" });
  await expect(fenetre).toContainText(
    "Seuls les administrateurs de l’équipe Communauté dev peuvent y ajouter un canal.",
  );
  await fenetre.getByRole("textbox", { name: "Nom", exact: true }).fill("sans-droit");
  await expect(fenetre.getByRole("button", { name: "Créer le canal" })).toBeDisabled();
});
