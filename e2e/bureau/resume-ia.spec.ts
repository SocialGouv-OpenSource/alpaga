// Prototype « Résumer les non-lus » (hors tronc) : ses écrans et leur accessibilité
// (RGAA), avec le moteur simulé de `?ia-simulee`. Rien ne part : le « résumé » est la
// liste des points attendus de la conversation fictive. La garde et les envois sont
// essayés dans le moteur (src-tauri/src/ia/ia_tests.rs).

import type { Page } from "@playwright/test";
import { contrastesFaibles, expect, focusDans, focusSansIndication, parcours, quiALeFocus, sansNom, test } from "../outils";

const canaux = (page: Page) => page.getByRole("navigation", { name: "Canaux" });
const resume = (page: Page) => page.getByRole("region", { name: /^Résumé des non-lus/ });

/** La démo, avec le moteur simulé du prototype. */
async function ouvrir(page: Page, depart: string) {
  await page.goto(`${depart}${depart.includes("?") ? "&" : "?"}ia-simulee`);
  await expect(page.getByRole("log", { name: "Messages qui arrivent" })).toBeAttached();
  await page.getByRole("navigation", { name: "Équipes" }).getByRole("button", { name: /^Essai IA/ }).click();
}

async function ouvrirReglages(page: Page) {
  await page.getByRole("button", { name: "Mon compte" }).click();
  await page.getByRole("menuitem", { name: "Résumé par IA (essai)" }).click();
  return page.getByRole("dialog", { name: "Résumé par IA" });
}

/** Active le réglage, avec le faux serveur local : aucune clé à saisir. */
async function activer(page: Page) {
  const reglages = await ouvrirReglages(page);
  await reglages.getByRole("checkbox", { name: /^Proposer « Résumer les non-lus »/ }).check();
  await reglages.getByRole("radio", { name: /^Faux serveur local/ }).check();
  await reglages.getByRole("button", { name: "Fermer", exact: true }).last().click();
  await expect(reglages).toBeHidden();
}

test("désactivé par défaut : rien n'est proposé avant le réglage", async ({ page, depart }) => {
  await ouvrir(page, depart);
  await canaux(page).getByRole("button", { name: /^copil-atlas/ }).click();
  await expect(page.getByRole("heading", { level: 1, name: "#copil-atlas" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Résumer les non-lus" })).toHaveCount(0);
  const reglages = await ouvrirReglages(page);
  await expect(reglages.getByRole("checkbox", { name: /^Proposer « Résumer les non-lus »/ })).not.toBeChecked();
  // Scaleway par défaut, sans clé ; aucun salon chiffré autorisé, aucun envoi au journal.
  await expect(reglages.getByRole("radio", { name: /^Scaleway/ })).toBeChecked();
  await expect(reglages.getByText("Aucune clé enregistrée.")).toBeVisible();
  await expect(reglages.getByText("Aucun envoi pour l’instant.")).toBeVisible();
  expect(await sansNom(reglages)).toEqual([]);
  expect(await contrastesFaibles(page, ".dialog")).toEqual([]);
});

test("salon chiffré : autorisation, aperçu, résumé, puis retour aux messages", async ({ page, depart, suivant }) => {
  await ouvrir(page, depart);
  await activer(page);
  await canaux(page).getByRole("button", { name: /^copil-atlas/ }).click();
  // Tout ce parcours se fait au clavier, comme le ferait une personne sans souris.
  await page.getByRole("button", { name: "Résumer les non-lus" }).focus();
  await page.keyboard.press("Enter");

  // Un salon chiffré demande d'abord l'accord de l'agent ; rien ne peut encore partir.
  const apercu = page.getByRole("alertdialog", { name: "Résumer les non-lus de #copil-atlas ?" });
  await expect(apercu.getByText("Ce salon est chiffré de bout en bout.")).toBeVisible();
  const annuler = apercu.getByRole("button", { name: "Annuler" });
  const envoyer = apercu.getByRole("button", { name: "Envoyer et résumer" });
  await expect(annuler).toBeFocused();
  await expect(envoyer).toBeDisabled();
  expect(await sansNom(apercu)).toEqual([]);
  // Tab atteint « Autoriser », qui n'est pas à la place du bouton d'envoi.
  const autoriser = apercu.getByRole("button", { name: "Autoriser le résumé dans ce salon" });
  await page.keyboard.press(suivant);
  await expect(autoriser).toBeFocused();
  await page.keyboard.press("Enter");

  // L'aperçu : combien, de quand à quand, vers qui. Le bouton activé a disparu : le
  // focus est sur « Annuler », pas perdu hors de la fenêtre.
  await expect(apercu.getByText("10 messages non lus, de 4 personnes")).toBeVisible();
  await expect(annuler).toBeFocused();
  await expect(apercu.getByText(/du mardi 15 décembre 2026 à 10:02 au mardi 15 décembre 2026 à 14:03/)).toBeVisible();
  await expect(apercu.getByText("Faux serveur local")).toBeVisible();
  await expect(apercu.getByText("Salon chiffré : vous avez autorisé le résumé ici.")).toBeVisible();
  expect(await sansNom(apercu)).toEqual([]);
  expect(await contrastesFaibles(page, ".dialog")).toEqual([]);

  // Tab fait le tour de la fenêtre sans en sortir : chaque contrôle est atteint, et se voit.
  const { arrets, boucle } = await parcours(page, suivant, 20);
  expect(boucle).toBe(true);
  expect(arrets.map((a) => a.quoi)).toEqual([
    "button « Envoyer et résumer »",
    "button « Voir le texte exact envoyé »",
    "button « Retirer l’autorisation »",
    "button « Annuler »",
  ]);
  expect(arrets.every((a) => a.visible)).toBe(true);
  expect(await focusDans(apercu), await quiALeFocus(page)).toBe(true);
  // Le dernier arrêt a encore le focus : la mesure compare l'aspect avec et sans.
  await annuler.focus();
  expect((await focusSansIndication(page)).filter((arret) => arret !== "button « Annuler »")).toEqual([]);

  // Le texte exact se déplie au clavier, et sa zone qui défile s'atteint par Tab.
  const deplier = apercu.getByRole("button", { name: "Voir le texte exact envoyé" });
  await expect(deplier).toHaveAttribute("aria-expanded", "false");
  await deplier.focus();
  await page.keyboard.press("Enter");
  const exact = apercu.getByRole("group", { name: "Texte exact envoyé au modèle" });
  await expect(exact).toContainText("Julie : Point d’étape avant le COPIL");
  await expect(exact).not.toContainText("Moreau");
  await expect(apercu.getByRole("button", { name: "Masquer le texte exact envoyé" })).toHaveAttribute("aria-expanded", "true");
  await page.keyboard.press(suivant);
  await expect(exact).toBeFocused();
  expect(await sansNom(apercu)).toEqual([]);
  expect(await contrastesFaibles(page, ".dialog")).toEqual([]);

  await envoyer.click();
  await expect(apercu).toBeHidden();

  // Le résumé : une région titrée, marquée « Généré par IA », où le focus arrive.
  const region = resume(page);
  const titre = region.getByRole("heading", { level: 2, name: "Résumé des non-lus Généré par IA" });
  await expect(titre).toBeFocused();
  await expect(region.getByRole("status")).toHaveText("Résumé terminé.");
  const texte = region.getByRole("group", { name: "Texte du résumé, généré par IA" });
  await expect(texte).toContainText("Simulation : aucun modèle n’a été appelé.");
  await expect(texte).toContainText("Nadia demande au lecteur de confirmer que le PV de recette du lot 1 est signé.");
  await expect(texte).toHaveAttribute("aria-busy", "false");
  // Du texte brut : aucun lien, aucun bouton tiré de son contenu.
  await expect(texte.locator("a, button")).toHaveCount(0);
  expect(await sansNom(region)).toEqual([]);
  expect(await contrastesFaibles(page, ".ia-summary")).toEqual([]);

  // Le lien vers les messages y mène, focus compris.
  await region.getByRole("button", { name: "Voir les 10 messages résumés" }).click();
  await expect(page.getByRole("separator", { name: "Nouveaux messages" })).toBeInViewport();
  expect(await page.evaluate(() => !!document.activeElement?.closest("main .scroller")), await quiALeFocus(page)).toBe(true);

  // Le journal garde une ligne de nombres, et le salon figure parmi les autorisés.
  const reglages = await ouvrirReglages(page);
  const ligne = reglages.getByRole("row").filter({ hasText: "copil-atlas" });
  await expect(ligne).toContainText("Faux serveur local");
  await expect(ligne).toContainText("Réponse reçue");
  await expect(reglages.getByRole("table")).not.toContainText("Julie");
  await reglages.getByRole("button", { name: "Retirer l’autorisation de copil-atlas" }).click();
  await expect(reglages.getByText(/^Aucun\. Un salon chiffré ne se résume/)).toBeVisible();
  await reglages.getByRole("button", { name: "Fermer", exact: true }).last().click();

  // Fermer le résumé rend le focus à la zone de saisie, et n'en laisse rien.
  await region.getByRole("button", { name: "Fermer le résumé" }).click();
  await expect(region).toHaveCount(0);
  await expect(page.getByRole("textbox", { name: "Message dans #copil-atlas" })).toBeFocused();
});

test("jamais dans un message direct ni dans un salon ouvert à des externes", async ({ page, depart }) => {
  await ouvrir(page, depart);
  await activer(page);
  await canaux(page).getByRole("button", { name: /^atelier-prestataires/ }).click();
  await expect(page.getByText("Pas de résumé par IA ici. Ce salon est ouvert à des externes : il n’est jamais résumé.")).toBeVisible();
  await expect(page.getByRole("button", { name: "Résumer les non-lus" })).toHaveCount(0);
  await canaux(page).getByRole("button", { name: /^Agnès Colin/ }).click();
  await expect(page.getByText("Pas de résumé par IA ici. Les messages directs ne sont jamais résumés.")).toBeVisible();
  await expect(page.getByRole("button", { name: "Résumer les non-lus" })).toHaveCount(0);
  expect(await contrastesFaibles(page, ".ia-offer")).toEqual([]);
  // Un salon public, non chiffré : l'aperçu vient sans autorisation.
  await canaux(page).getByRole("button", { name: /^pause-cafe/ }).click();
  await page.getByRole("button", { name: "Résumer les non-lus" }).click();
  const apercu = page.getByRole("alertdialog", { name: "Résumer les non-lus de #pause-cafe ?" });
  await expect(apercu.getByText("8 messages non lus, de 6 personnes")).toBeVisible();
  await expect(apercu.getByText(/Salon chiffré/)).toHaveCount(0);
  await page.keyboard.press("Escape");
  await expect(apercu).toBeHidden();
  await expect(resume(page)).toHaveCount(0);
});

test("évaluation : refusée si désactivée, puis confirmée, suivie, et ses trois fichiers", async ({ page, depart }) => {
  await ouvrir(page, depart);
  const reglages = await ouvrirReglages(page);
  const preparer = reglages.getByRole("button", { name: "Préparer l’évaluation…" });
  // Réglage désactivé : le moteur refuse, rien n'est proposé à envoyer.
  await preparer.click();
  await expect(reglages.getByRole("alert")).toHaveText("Le résumé par IA est désactivé dans les réglages.");
  await reglages.getByRole("checkbox", { name: /^Proposer « Résumer les non-lus »/ }).check();
  await reglages.getByRole("radio", { name: /^Faux serveur local/ }).check();
  await reglages.getByRole("textbox", { name: "Second modèle à comparer (facultatif)" }).fill("autre-modele");

  // L'agent voit combien de demandes partent, et vers qui, avant de confirmer.
  await preparer.click();
  await expect(reglages.getByText(/^40 demandes vont partir vers Faux serveur local/)).toBeVisible();
  expect(await sansNom(reglages)).toEqual([]);
  expect(await contrastesFaibles(page, ".ia-eval")).toEqual([]);
  await reglages.getByRole("button", { name: "Envoyer les 40 demandes" }).click();

  await expect(reglages.getByText("Évaluation terminée : 40 demandes.")).toBeVisible();
  await expect(reglages.getByText(/Ne donnez pas la clé aux personnes qui notent\./)).toBeVisible();
  await expect(reglages.getByRole("button", { name: "Montrer la grille dans son dossier" })).toBeVisible();
  expect(await contrastesFaibles(page, ".ia-eval")).toEqual([]);
});
