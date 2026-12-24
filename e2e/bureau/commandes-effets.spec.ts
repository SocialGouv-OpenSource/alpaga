// Commandes « / » (#742), une par une, avec leur effet à l'écran (#988), en mode démo. La
// liste qui s'ouvre à la frappe, `/me` et une commande inconnue ont leur essai dans
// `commandes.spec.ts`, `/visio` dans `visio.spec.ts` et `/dnd` dans `parcours.spec.ts` ; les
// règles de chaque commande ont leurs essais Vitest (`store.commands.test.ts`). Rien ne jouait
// `/shrug`, `/msg`, `/join`, `/leave`, `/mute`, `/invite` ni `/header` dans un navigateur.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const saisie = (page: Page) => page.getByRole("textbox", { name: /^Message dans / });
const titre = (page: Page) => page.getByRole("heading", { level: 1 });
const canaux = (page: Page) => page.getByRole("navigation", { name: "Canaux" });
const dernierMessage = (page: Page) => page.getByRole("main").locator(".msg[data-id]").last();
const annonce = (page: Page) => page.locator(".toast");
const commandes = (page: Page) => page.getByRole("listbox", { name: "Commandes" });

/** Envoie une commande suivie d'un texte : la liste des commandes est déjà refermée. */
async function envoyer(page: Page, texte: string) {
  await saisie(page).fill(texte);
  await saisie(page).press("Enter");
}

/**
 * Tape une commande sans rien derrière, comme une personne : la liste la propose, Entrée
 * l'insère, puis Entrée l'envoie.
 */
async function lancer(page: Page, commande: string) {
  await saisie(page).fill("");
  await saisie(page).focus();
  await page.keyboard.type(commande);
  await expect(commandes(page).getByRole("option")).toHaveCount(1);
  await page.keyboard.press("Enter");
  await expect(saisie(page)).toHaveValue(`${commande} `);
  await page.keyboard.press("Enter");
}

test("/shrug ajoute le haussement d'épaules à la fin du message, ou l'envoie seul (#988)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await envoyer(page, "/shrug tant pis");
  await expect(dernierMessage(page).locator(".md")).toHaveText("tant pis ¯\\_(ツ)_/¯");
  await expect(saisie(page)).toHaveValue("");
  await lancer(page, "/shrug");
  await expect(dernierMessage(page).locator(".md")).toHaveText("¯\\_(ツ)_/¯");
});

test("/msg ouvre la conversation avec la personne choisie et y envoie le message (#988)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await saisie(page).focus();
  await page.keyboard.type("/msg @kar");
  await page.getByRole("listbox", { name: "Personnes à mentionner" }).getByRole("option", { name: /Karim Benali/ }).click();
  await expect(saisie(page)).toHaveValue("/msg @Karim Benali ");
  await page.keyboard.type("on se voit à 14 h ?");
  await page.keyboard.press("Enter");
  // La conversation privée est ouverte, et le message y est : rien n'est parti dans #général.
  await expect(titre(page)).toHaveText("Karim Benali");
  await expect(dernierMessage(page).locator(".md")).toHaveText("on se voit à 14 h ?");
  await expect(canaux(page).getByRole("button", { name: /^Karim Benali/ })).toHaveAttribute("aria-current", "page");
  await canaux(page).getByRole("button", { name: "général", exact: true }).click();
  await expect(titre(page)).toHaveText("#général");
  await expect(page.getByRole("main").locator(".msg").filter({ hasText: "on se voit à 14 h" })).toHaveCount(0);

  // Sans personne choisie dans la liste : la commande ne part pas, et dit quoi faire.
  await envoyer(page, "/msg bonjour");
  await expect(annonce(page)).toHaveText(
    "Nommez la personne après /msg : tapez « @ » puis choisissez-la dans la liste.",
  );
  await expect(saisie(page)).toHaveValue("/msg bonjour");
  await expect(titre(page)).toHaveText("#général");
});

test("/join ouvre un canal déjà rejoint, rejoint un canal de l'équipe, et dit quand il n'existe pas (#988)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await envoyer(page, "/join annonces");
  await expect(titre(page)).toHaveText("#annonces");
  await expect(saisie(page)).toHaveValue("");

  // Un canal de l'équipe où l'on n'est pas encore : rejoint, ouvert, et dans la liste.
  await expect(canaux(page).getByRole("button", { name: /^data-ia/ })).toHaveCount(0);
  await envoyer(page, "/join data-ia");
  await expect(titre(page)).toHaveText("#data-ia");
  await expect(canaux(page).getByRole("button", { name: "data-ia", exact: true })).toHaveAttribute(
    "aria-current",
    "page",
  );

  await envoyer(page, "/join inconnu");
  await expect(annonce(page)).toHaveText("Aucun canal « inconnu » dans cette équipe.");
  await expect(saisie(page)).toHaveValue("/join inconnu");
  await expect(titre(page)).toHaveText("#data-ia");
});

test("/leave demande confirmation avant de quitter le canal (#988)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await lancer(page, "/leave");
  const fenetre = page.getByRole("alertdialog", { name: /^Quitter #général/ });
  await expect(fenetre).toContainText("Vous pourrez le rejoindre à nouveau depuis « Parcourir les canaux ».");
  await expect(saisie(page)).toHaveValue("");
  // « Annuler » : rien n'est quitté.
  await fenetre.getByRole("button", { name: "Annuler" }).click();
  await expect(fenetre).toBeHidden();
  await expect(titre(page)).toHaveText("#général");
  await expect(canaux(page).getByRole("button", { name: "général", exact: true })).toBeVisible();

  await lancer(page, "/leave");
  await fenetre.getByRole("button", { name: "Quitter le canal" }).click();
  await expect(fenetre).toBeHidden();
  await expect(canaux(page).getByRole("button", { name: "général", exact: true })).toHaveCount(0);
});

test("/mute coupe les notifications du canal, puis les rétablit (#988)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const rangee = canaux(page).locator('[data-row="general"]');
  await expect(rangee).toHaveAccessibleName("général");
  await lancer(page, "/mute");
  await expect(rangee).toHaveAccessibleName("général, notifications coupées");
  await expect(rangee.getByTitle("Notifications coupées")).toBeVisible();
  await expect(saisie(page)).toHaveValue("");
  await lancer(page, "/mute");
  await expect(rangee).toHaveAccessibleName("général");
  await expect(rangee.getByTitle("Notifications coupées")).toHaveCount(0);
});

test("/invite invite la personne choisie, et le dit (#988)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await saisie(page).focus();
  // La liste propose les membres du canal, lus un peu après la première « @ » ; avant, ceux qui
  // y ont écrit. L'essai choisit donc un membre, que seule la liste chargée propose : il ne
  // dépend pas de la vitesse de la machine. Que /invite ne puisse nommer que quelqu'un qui est
  // déjà dans le canal est un défaut à part, dit dans la PR.
  await page.keyboard.type("/invite @sop");
  await page.getByRole("listbox", { name: "Personnes à mentionner" }).getByRole("option", { name: /Sophie Martin/ }).click();
  await expect(saisie(page)).toHaveValue("/invite @Sophie Martin ");
  await page.keyboard.press("Enter");
  await expect(annonce(page)).toHaveText("Invitation envoyée à Sophie Martin.");
  await expect(saisie(page)).toHaveValue("");

  await lancer(page, "/invite");
  await expect(annonce(page)).toHaveText(
    "Nommez la personne après /invite : tapez « @ » puis choisissez-la dans la liste.",
  );
  await expect(saisie(page)).toHaveValue("/invite ");
});

test("/header change la description du canal, ou l'efface (#988)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const description = page.locator("main header .head-topic");
  await expect(description).toHaveText("Informations de la direction");
  await envoyer(page, "/header Informations et annonces de la direction");
  await expect(annonce(page)).toHaveText("Description du canal changée.");
  await expect(description).toHaveText("Informations et annonces de la direction");
  await expect(saisie(page)).toHaveValue("");

  await lancer(page, "/header");
  await expect(annonce(page)).toHaveText("Description du canal effacée.");
  await expect(description).toHaveText("Aucun objet défini");
});
