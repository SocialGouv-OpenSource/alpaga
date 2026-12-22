// Sondages (#627, #637), en mode démo : voter dans un sondage reçu et changer son vote, en
// créer un depuis la zone de saisie, puis le clore. Le canal « café » de la démo en a un,
// aux votes visibles ; un vote part 600 ms après le dernier choix (`VOTE_DELAY`, `Polls.tsx`).
// La création au téléphone n'existe pas encore : ces essais sont ceux du bureau (#939).
import type { Locator, Page } from "@playwright/test";
import { enAttente, expect, ouvrirDemo, test } from "../outils";

const sondage = (page: Page, question: string) => page.getByRole("main").getByRole("group", { name: question });
const bas = (carte: Locator) => carte.locator(".poll-foot");
const creation = (page: Page) => page.getByRole("dialog", { name: "Créer un sondage" });

async function ouvrirCanal(page: Page, nom: string) {
  await page
    .getByRole("navigation", { name: "Canaux" })
    .getByRole("button", { name: new RegExp(`^${nom}(,|$)`) })
    .click();
  await expect(page.getByRole("heading", { level: 1, name: new RegExp(nom) })).toBeVisible();
}

/** Ouvre « Créer un sondage » et remplit la question et les réponses. */
async function preparer(page: Page, question: string, reponses: string[]) {
  await page.getByRole("button", { name: "Créer un sondage" }).click();
  const fenetre = creation(page);
  await expect(fenetre.getByRole("textbox", { name: "Question" })).toBeFocused();
  await fenetre.getByRole("textbox", { name: "Question" }).fill(question);
  for (const [i, reponse] of reponses.entries()) {
    if (i >= 2) await fenetre.getByRole("button", { name: "Ajouter une réponse" }).click();
    await fenetre.getByRole("textbox", { name: `Réponse ${i + 1}`, exact: true }).fill(reponse);
  }
  return fenetre;
}

test("voter dans un sondage reçu, puis changer son vote (#627)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await ouvrirCanal(page, "café");
  const carte = sondage(page, "Pot de fin d’année : quel jour ?");
  await expect(carte.getByRole("radio")).toHaveCount(3);
  await expect(bas(carte)).toHaveText("12 votes · une seule réponse");
  // Le sondage d'une autre personne ne se clôt pas d'ici.
  await expect(carte.getByRole("button")).toHaveCount(0);

  await carte.getByRole("radio", { name: /^Vendredi 19/ }).check();
  // Le vote est revenu du serveur : la réponse et le total comptent une voix de plus.
  await expect(carte.getByRole("radio", { name: "Vendredi 19 8 votes" })).toBeChecked();
  await expect(bas(carte)).toHaveText("13 votes · vous pouvez changer votre vote");

  // Changer d'avis déplace la voix, sans en ajouter une.
  await carte.getByRole("radio", { name: /^Jeudi 18/ }).check();
  await expect(carte.getByRole("radio", { name: "Jeudi 18 5 votes" })).toBeChecked();
  await expect(carte.getByRole("radio", { name: "Vendredi 19 7 votes" })).not.toBeChecked();
  await expect(carte.getByRole("radio", { name: "Lundi 22 1 vote" })).not.toBeChecked();
  await expect(bas(carte)).toHaveText("13 votes · vous pouvez changer votre vote");

  // Le vote est dans le canal, pas seulement à l'écran : il est encore là au retour.
  await ouvrirCanal(page, "général");
  await ouvrirCanal(page, "café");
  await expect(carte.getByRole("radio", { name: "Jeudi 18 5 votes" })).toBeChecked();
});

test("créer un sondage aux votes cachés, y voter, puis le clore en deux clics (#637)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await page.getByRole("button", { name: "Créer un sondage" }).click();
  const fenetre = creation(page);
  await expect(fenetre).toContainText("Dans #général");
  const question = fenetre.getByRole("textbox", { name: "Question" });
  const creer = fenetre.getByRole("button", { name: "Créer le sondage" });
  await expect(question).toBeFocused();

  // Il faut une question et deux réponses.
  await expect(creer).toBeDisabled();
  await question.fill("Atelier de janvier : matin ou après-midi ?");
  await fenetre.getByRole("textbox", { name: "Réponse 1" }).fill("Matin");
  await expect(creer).toBeDisabled();
  await fenetre.getByRole("textbox", { name: "Réponse 2" }).fill("Après-midi");
  await expect(creer).toBeEnabled();

  // Une réponse de plus prend le focus ; retirée, elle le rend à celle d'avant.
  await fenetre.getByRole("button", { name: "Ajouter une réponse" }).click();
  await expect(fenetre.getByRole("textbox", { name: "Réponse 3" })).toBeFocused();
  await fenetre.getByRole("textbox", { name: "Réponse 3" }).fill("Peu importe");
  await fenetre.getByRole("button", { name: "Retirer la réponse 3" }).click();
  await expect(fenetre.getByRole("textbox", { name: /^Réponse \d+$/ })).toHaveCount(2);
  await expect(fenetre.getByRole("textbox", { name: "Réponse 2" })).toBeFocused();
  // À deux réponses, plus rien à retirer.
  await expect(fenetre.getByRole("button", { name: /^Retirer la réponse/ })).toHaveCount(0);

  await fenetre.getByRole("radio", { name: /^Visibles à la clôture/ }).check();
  await creer.click();
  await expect(fenetre).toBeHidden();

  // Le sondage est dans le canal : ses réponses, sans aucun nombre de votes.
  const carte = sondage(page, "Atelier de janvier : matin ou après-midi ?");
  const matin = carte.getByRole("radio", { name: "Matin", exact: true });
  await expect(matin).toBeEnabled();
  await expect(carte.getByRole("radio", { name: "Après-midi", exact: true })).toBeEnabled();
  await expect(carte.getByRole("radio")).toHaveCount(2);
  await expect(bas(carte)).toContainText("0 vote · résultats à la clôture · une seule réponse");

  await matin.check();
  await expect(bas(carte)).toContainText("1 vote · résultats à la clôture · vous pouvez changer votre vote");
  await expect(carte.locator(".poll-count")).toHaveCount(0);

  // La clôture est définitive : un premier clic demande confirmation, le second clôt.
  await carte.getByRole("button", { name: "Clore le sondage" }).click();
  await expect(matin).toBeEnabled();
  await carte.getByRole("button", { name: "Confirmer la clôture" }).click();
  await expect(bas(carte)).toHaveText("Sondage clos · 1 vote");
  // Clos : les votes se voient, la réponse gagnante est mise en avant, et plus personne ne vote.
  await expect(carte.getByRole("radio", { name: "Matin 1 vote" })).toBeDisabled();
  await expect(carte.getByRole("radio", { name: "Matin 1 vote" })).toBeChecked();
  await expect(carte.getByRole("radio", { name: "Après-midi 0 vote" })).toBeDisabled();
  await expect(carte.locator(".poll-answer.best")).toHaveText(/^Matin/);
  await expect(carte.locator(".poll-answer.best")).toHaveCount(1);
  await expect(carte.getByRole("button")).toHaveCount(0);
});

test("« Confirmer la clôture » quitté sans clic : la clôture est abandonnée, le sondage reste ouvert (#637)", async ({
  page,
  depart,
  browserName,
}) => {
  // WebKit ne donne pas le focus au bouton cliqué : il ne le perd jamais, et reste armé (#984).
  if (browserName === "webkit") enAttente("#984");
  await ouvrirDemo(page, depart);
  const fenetre = await preparer(page, "Qui apporte le café ?", ["Moi", "Pas moi"]);
  await fenetre.getByRole("button", { name: "Créer le sondage" }).click();
  await expect(fenetre).toBeHidden();
  const carte = sondage(page, "Qui apporte le café ?");
  const clore = carte.getByRole("button", { name: "Clore le sondage" });
  const confirmer = carte.getByRole("button", { name: "Confirmer la clôture" });

  await clore.click();
  await expect(confirmer).toBeVisible();
  // Un clic ailleurs : le bouton reprend son nom, et un seul clic ne suffit de nouveau plus.
  await page.getByRole("textbox", { name: /^Message dans / }).click();
  await expect(clore).toBeVisible();
  await expect(confirmer).toHaveCount(0);
  await clore.click();
  await expect(confirmer).toBeVisible();
  await expect(carte.getByRole("radio", { name: /^Moi/ })).toBeEnabled();
  await expect(bas(carte)).not.toContainText("Sondage clos");
});

test("plusieurs réponses possibles : des cases à cocher, et une seule voix par personne (#637)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  const fenetre = await preparer(page, "Quels jours de présence ?", ["Lundi", "Mardi", "Jeudi"]);
  await fenetre.getByRole("checkbox", { name: /^Plusieurs réponses possibles/ }).check();
  await fenetre.getByRole("button", { name: "Créer le sondage" }).click();
  await expect(fenetre).toBeHidden();

  const carte = sondage(page, "Quels jours de présence ?");
  await expect(carte.getByRole("checkbox")).toHaveCount(3);
  await expect(carte.getByRole("radio")).toHaveCount(0);
  await expect(bas(carte)).toContainText("0 vote · jusqu’à 3 réponses");

  await carte.getByRole("checkbox", { name: /^Lundi/ }).check();
  await carte.getByRole("checkbox", { name: /^Jeudi/ }).check();
  await expect(carte.getByRole("checkbox", { name: "Lundi 1 vote" })).toBeChecked();
  await expect(carte.getByRole("checkbox", { name: "Jeudi 1 vote" })).toBeChecked();
  await expect(carte.getByRole("checkbox", { name: "Mardi 0 vote" })).not.toBeChecked();
  // Deux réponses cochées, une seule personne a voté.
  await expect(bas(carte)).toContainText("1 vote · vous pouvez changer votre vote");
});

test("« Annuler » et Échap ferment la fenêtre sans rien créer (#637)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const messages = page.getByRole("main").locator(".msg[data-id]");
  const avant = await messages.count();

  let fenetre = await preparer(page, "Un sondage abandonné", ["Oui", "Non"]);
  await fenetre.getByRole("button", { name: "Annuler" }).click();
  await expect(fenetre).toBeHidden();

  // Rouverte, la fenêtre est vide : rien n'est gardé d'un sondage abandonné.
  await page.getByRole("button", { name: "Créer un sondage" }).click();
  fenetre = creation(page);
  await expect(fenetre.getByRole("textbox", { name: "Question" })).toHaveValue("");
  await expect(fenetre.getByRole("textbox", { name: "Réponse 1" })).toHaveValue("");
  await fenetre.getByRole("textbox", { name: "Question" }).fill("Un autre sondage abandonné");
  await page.keyboard.press("Escape");
  await expect(fenetre).toBeHidden();

  await expect(page.getByRole("main").getByRole("group", { name: /abandonné/ })).toHaveCount(0);
  await expect(messages).toHaveCount(avant);
});
