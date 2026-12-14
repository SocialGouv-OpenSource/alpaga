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

test("chercher un message avec ⌘ K, tous les résultats avec ⌘ Entrée, puis aller à un canal (#178)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await page.keyboard.press("ControlOrMeta+k");
  const allerA = page.getByRole("dialog", { name: "Aller à ou rechercher" });
  await expect(allerA.getByRole("combobox")).toBeFocused();
  await page.keyboard.type("Revue de code");
  // Après les canaux et les personnes : les messages les plus récents qui contiennent le texte.
  const message = allerA.getByRole("option", { name: /Revue de code ouverte/ });
  await expect(message).toBeVisible();
  // Le message ouvre son canal, dans une autre équipe, et y est surligné.
  await message.click();
  await expect(allerA).toBeHidden();
  await expect(titre(page, "#atlas-dev")).toBeVisible();
  await expect(page.getByRole("main").locator(".msg.found")).toContainText("Revue de code ouverte");

  // ⌘ Entrée : tous les messages trouvés, dans le panneau de recherche.
  await page.keyboard.press("ControlOrMeta+k");
  await page.keyboard.type("migration");
  await expect(allerA.getByRole("option", { name: /^Voir les \d+ messages qui contiennent « migration »/ })).toBeVisible();
  await page.keyboard.press("ControlOrMeta+Enter");
  await expect(allerA).toBeHidden();
  const recherche = page.getByRole("complementary", { name: "Recherche" });
  await expect(recherche.getByRole("searchbox")).toHaveValue("migration");
  await expect(recherche.getByRole("searchbox")).toBeFocused();
  await expect(recherche.locator(".result").first()).toBeVisible();

  await page.keyboard.press("ControlOrMeta+k");
  await page.keyboard.type("café");
  await page.keyboard.press("Enter");
  await expect(allerA).toBeHidden();
  await expect(titre(page, "#café")).toBeVisible();
});

test("⌘ F cherche dans le canal ouvert ; Mentions est la recherche, filtrée (#178)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await page.keyboard.press("ControlOrMeta+f");
  const fenetre = page.getByRole("dialog", { name: "Rechercher dans #général" });
  await expect(fenetre.getByRole("combobox")).toBeFocused();
  await page.keyboard.type("le");
  await expect(fenetre.getByText("Messages de #général", { exact: true })).toBeVisible();
  const trouves = fenetre.getByRole("option", { name: / · #général/ });
  await expect(trouves.first()).toBeVisible();
  expect(await fenetre.getByRole("option").filter({ hasNotText: "#général" }).count()).toBe(1);
  // Le retour arrière, champ vide, retire la portée : on cherche partout.
  for (let i = 0; i < 3; i++) await page.keyboard.press("Backspace");
  await expect(page.getByRole("dialog", { name: "Aller à ou rechercher" })).toBeVisible();
  await page.keyboard.press("Escape");

  // Mentions : le panneau de recherche, « Mentions de moi » allumé.
  await page.getByRole("navigation", { name: "Canaux" }).getByRole("button", { name: /^Mentions/ }).click();
  const mentions = page.getByRole("complementary", { name: "Mentions" });
  const filtre = mentions.getByRole("button", { name: "Mentions de moi" });
  await expect(filtre).toHaveAttribute("aria-pressed", "true");
  const toutes = await mentions.locator(".result").count();
  expect(toutes).toBeGreaterThan(1);
  // Dans : un seul canal.
  const dans = mentions.getByRole("combobox", { name: "Dans quel canal" });
  await dans.selectOption({ label: "#équipe-produit" });
  await expect(mentions.locator(".filter-chip.on", { hasText: "Dans : #équipe-produit" })).toBeVisible();
  await expect(mentions.locator(".result")).not.toHaveCount(toutes);
  for (const lieu of await mentions.locator(".result-where").allTextContents()) expect(lieu).toContain("#équipe-produit");
  // Sans le filtre Mentions de moi, c'est la recherche.
  await filtre.click();
  await expect(page.getByRole("complementary", { name: "Recherche" })).toBeVisible();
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
