// Parcours du bureau en mode démo (#116) : ce qu'un agent fait chaque jour, de bout en bout,
// dans Chromium, base de WebView2 sous Windows, et WebKit, moteur de l'app sur Mac.
// L'interface seule : ni le moteur Rust, ni Tchap. Les données de la démo sont fictives.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const canaux = (page: Page) => page.getByRole("navigation", { name: "Canaux" });
const titre = (page: Page, nom: string) => page.getByRole("heading", { level: 1, name: nom });
const derniereLigne = (page: Page) => page.getByRole("main").locator(".msg[data-id]").last();

test("ouvrir une équipe et un canal, puis envoyer un message", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const atlas = page.getByRole("navigation", { name: "Équipes" }).getByRole("button", { name: /^Projet Atlas/ });
  await atlas.click();
  await expect(atlas).toHaveAttribute("aria-pressed", "true");
  await canaux(page).getByRole("button", { name: /^atlas-dev(,|$)/ }).click();
  await expect(titre(page, "#atlas-dev")).toBeVisible();
  await expect(page.getByRole("main")).toContainText("Revue de code ouverte");

  // Le canal ouvert, le focus est dans sa zone de saisie : on écrit aussitôt.
  const saisie = page.getByRole("textbox", { name: "Message dans #atlas-dev" });
  await expect(saisie).toBeFocused();
  await page.keyboard.type("Je regarde la revue avant midi.");
  await page.keyboard.press("Enter");
  await expect(derniereLigne(page)).toContainText("Je regarde la revue avant midi.");
  await expect(saisie).toHaveValue("");
  // Son propre message n'est pas annoncé aux lecteurs d'écran (#155).
  await expect(page.getByRole("log", { name: "Messages qui arrivent" })).not.toContainText("Je regarde la revue");
});

test("répondre dans un fil, puis le retrouver dans « Mes fils »", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const message = derniereLigne(page);
  // Le bouton est dans la barre qui apparaît au survol ou au focus : on y va au clavier.
  await message.getByRole("button", { name: "Répondre dans le fil" }).focus();
  await page.keyboard.press("Enter");
  const fil = page.getByRole("complementary", { name: "Fil de discussion" });
  await expect(fil).toBeVisible();
  const saisie = fil.getByRole("textbox", { name: "Répondre dans le fil" });
  await expect(saisie).toBeFocused();
  await page.keyboard.type("Je m’inscris pour le séminaire.");
  await page.keyboard.press("Enter");
  await expect(fil).toContainText("Je m’inscris pour le séminaire.");
  await expect(saisie).toHaveValue("");
  await expect(message.getByRole("button", { name: /^\d+ réponses?/ })).toBeVisible();
  await fil.getByRole("button", { name: "Fermer le panneau" }).click();
  await expect(fil).toBeHidden();

  await canaux(page).getByRole("button", { name: /^Fils de discussion/ }).click();
  await expect(titre(page, "Fils de discussion")).toBeVisible();
  const mesFils = page.getByRole("group", { name: "Fils affichés" }).getByRole("button", { name: "Mes fils" });
  await mesFils.click();
  await expect(mesFils).toHaveAttribute("aria-pressed", "true");
  // Le fil y figure depuis la réponse : le message d'origine et le nombre de réponses.
  await page.getByRole("main").getByRole("button", { name: /^#général · .* 1 réponse ·/ }).click();
  await expect(fil).toContainText("Je m’inscris pour le séminaire.");
});

test("chercher un message, puis aller à un canal avec ⌘ K", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await page.getByRole("button", { name: "Rechercher dans les messages" }).click();
  const recherche = page.getByRole("complementary", { name: "Recherche" });
  await expect(recherche.getByRole("searchbox")).toBeFocused();
  await page.keyboard.type("Revue de code");
  const resultat = recherche.getByRole("button", { name: /Revue de code ouverte/ });
  await expect(resultat).toBeVisible();
  // Le résultat ouvre son canal, dans une autre équipe.
  await resultat.click();
  await expect(titre(page, "#atlas-dev")).toBeVisible();

  await page.keyboard.press("ControlOrMeta+k");
  const allerA = page.getByRole("dialog", { name: "Aller à un canal, une personne ou une équipe" });
  await expect(allerA).toBeVisible();
  await expect(allerA.getByRole("combobox")).toBeFocused();
  await page.keyboard.type("café");
  await page.keyboard.press("Enter");
  await expect(allerA).toBeHidden();
  await expect(titre(page, "#café")).toBeVisible();
});

test("thèmes clair et sombre, gardés d'un lancement à l'autre", async ({ page, depart }) => {
  await page.emulateMedia({ colorScheme: "light" });
  await ouvrirDemo(page, depart);
  const html = page.locator("html");
  await expect(html).toHaveAttribute("data-theme", "light");
  const apparence = async () => {
    await page.getByRole("button", { name: "Mon compte", exact: true }).click();
    await page.getByRole("menuitem", { name: "Apparence" }).click();
    const fenetre = page.getByRole("dialog", { name: "Apparence" });
    await expect(fenetre).toBeVisible();
    return fenetre;
  };

  await (await apparence()).getByRole("radio", { name: /Sombre/ }).check();
  await expect(html).toHaveAttribute("data-theme", "dark");
  await page.keyboard.press("Escape");
  await page.reload();
  await expect(page.getByRole("log", { name: "Messages qui arrivent" })).toBeAttached();
  await expect(html).toHaveAttribute("data-theme", "dark");

  // « Système » suit le réglage du système, même quand il change.
  const fenetre = await apparence();
  await fenetre.getByRole("radio", { name: /Système/ }).check();
  await expect(html).toHaveAttribute("data-theme", "light");
  await page.emulateMedia({ colorScheme: "dark" });
  await expect(html).toHaveAttribute("data-theme", "dark");
  await fenetre.getByRole("radio", { name: /Clair/ }).check();
  await expect(html).toHaveAttribute("data-theme", "light");
});

test("pièces jointes : rien n'est montré avant le feu vert de l'antivirus", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await canaux(page).getByRole("button", { name: /^support-utilisateurs(,|$)/ }).click();
  await expect(titre(page, "#support-utilisateurs")).toBeVisible();
  const conversation = page.getByRole("main");
  const carte = (nom: string) => conversation.locator(".attachment", { hasText: nom });

  // L'export est encore en cours d'analyse quand le canal s'ouvre.
  await expect(carte("export-canaux.csv")).toContainText("Analyse antivirus…");
  // L'image, avec sa légende ; la carte du PDF, avec son type et sa taille.
  await expect(conversation.getByRole("img", { name: "plan-de-bascule.png" })).toBeVisible();
  await expect(conversation).toContainText("Le plan de bascule validé ce matin");
  await expect(carte("fiche-premiers-pas.pdf")).toContainText("PDF · 1,2 Mo");
  // Le classeur à macros est refusé : une carte rouge, sans aperçu.
  await expect(carte("suivi-canaux.xlsm")).toHaveClass(/blocked/);
  await expect(carte("suivi-canaux.xlsm")).toContainText("Bloqué par l’antivirus de Tchap");
});

test("image en grand : le focus, la fermeture et la copie", async ({ page, depart, browserName, context }) => {
  await ouvrirDemo(page, depart);
  await canaux(page).getByRole("button", { name: /^support-utilisateurs(,|$)/ }).click();
  const vignette = page.getByRole("main").getByRole("button", { name: "Ouvrir plan-de-bascule.png" });
  const visionneuse = page.getByRole("dialog", { name: "plan-de-bascule.png" });
  const fermer = visionneuse.getByRole("button", { name: "Fermer" });

  // Ouverte, elle donne le focus à « Fermer » ; Échap la referme et le rend à la vignette.
  await vignette.click();
  await expect(visionneuse).toContainText("Julie Moreau · 09:40 · 86 Ko");
  await expect(fermer).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(visionneuse).toBeHidden();
  await expect(vignette).toBeFocused();

  // Un clic sur le fond, puis « Fermer », la referment de même.
  await vignette.click();
  await expect(fermer).toBeFocused();
  await page.locator(".viewer-stage").click({ position: { x: 4, y: 4 } });
  await expect(visionneuse).toBeHidden();
  await expect(vignette).toBeFocused();
  await vignette.click();
  await fermer.click();
  await expect(visionneuse).toBeHidden();
  await expect(vignette).toBeFocused();

  // La copie : l'image du moteur (un JPEG dans la démo) arrive en PNG dans le presse-papiers.
  if (browserName === "chromium") await context.grantPermissions(["clipboard-read", "clipboard-write"]);
  await vignette.click();
  await visionneuse.getByRole("button", { name: "Copier l’image" }).click();
  await expect(page.locator(".toast")).toHaveText("Image copiée");
  // WebKit ne laisse relire le presse-papiers qu'au geste de l'utilisateur : le toast suffit.
  if (browserName !== "chromium") return;
  const types = await page.evaluate(async () => (await navigator.clipboard.read()).flatMap((item) => item.types));
  expect(types).toContain("image/png");
});

test("pièces jointes : enregistrées dans Téléchargements, sans rien écraser", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await canaux(page).getByRole("button", { name: /^support-utilisateurs(,|$)/ }).click();
  const conversation = page.getByRole("main");
  const carte = conversation.locator(".attachment", { hasText: "fiche-premiers-pas.pdf" });
  const telecharger = carte.getByRole("button", { name: "Télécharger fiche-premiers-pas.pdf" });

  await telecharger.click();
  await expect(page.locator(".toast")).toHaveText("Enregistré dans Téléchargements : fiche-premiers-pas.pdf");
  await expect(carte).toContainText("Enregistré · Afficher dans le dossier");
  // Le même fichier une seconde fois : un nouveau nom, le premier reste.
  await telecharger.click();
  await expect(page.locator(".toast")).toHaveText("Enregistré dans Téléchargements : fiche-premiers-pas (1).pdf");
  // L'image s'enregistre aussi depuis la visionneuse ; le fichier refusé n'a pas de bouton.
  await conversation.getByRole("button", { name: "Ouvrir plan-de-bascule.png" }).click();
  await page.getByRole("dialog", { name: "plan-de-bascule.png" }).getByRole("button", { name: "Télécharger" }).click();
  await expect(page.locator(".toast")).toHaveText("Enregistré dans Téléchargements : plan-de-bascule.png");
  await page.keyboard.press("Escape");
  await expect(conversation.locator(".attachment.blocked").getByRole("button")).toHaveCount(0);
});
