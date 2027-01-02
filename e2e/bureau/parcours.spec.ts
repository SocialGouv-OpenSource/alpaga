// Parcours du bureau en mode démo (#116) : ce qu'un agent fait chaque jour, de bout en bout,
// dans Chromium, base de WebView2 sous Windows, et WebKit, moteur de l'app sur Mac.
// L'interface seule : ni le moteur Rust, ni Tchap. Les données de la démo sont fictives.
import type { Page } from "@playwright/test";
import { expect, guetter, ouvrirDemo, test } from "../outils";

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

test("répondre en citant un message, comme dans Tchap (#603)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const message = derniereLigne(page);
  const saisie = page.getByRole("textbox", { name: /^Message dans / });
  // L'action est dans la barre du survol, à côté de « Répondre dans le fil » : on y va au clavier.
  await message.getByRole("button", { name: "Répondre en citant" }).focus();
  await page.keyboard.press("Enter");
  await expect(saisie).toBeFocused();
  const contexte = page.getByRole("main").locator(".composer-context");
  await expect(contexte).toContainText("En réponse à");

  // Échap annule la réponse, sans effacer ce qui est écrit.
  await page.keyboard.type("Brouillon");
  await page.keyboard.press("Escape");
  await expect(contexte).toBeHidden();
  await expect(saisie).toHaveValue("Brouillon");
  await saisie.fill("");

  await message.getByRole("button", { name: "Répondre en citant" }).focus();
  await page.keyboard.press("Enter");
  // La zone de saisie prend le focus juste après le rendu : ce qui serait tapé avant
  // irait au message, et le début de la réponse se perdrait.
  await expect(saisie).toBeFocused();
  await expect(contexte).toContainText("En réponse à");
  const auteur = ((await contexte.locator("strong").textContent()) ?? "").replace("En réponse à", "").trim();
  await page.keyboard.type("Oui, je m’en occupe.");
  await page.keyboard.press("Enter");
  await expect(contexte).toBeHidden();
  const reponse = derniereLigne(page);
  await expect(reponse).toContainText("Oui, je m’en occupe.");
  // Le message cité, au-dessus de la réponse (#602).
  await expect(reponse.locator(".msg-reply")).toContainText(auteur);
});

test("répondre en citant : le message cité n'a plus ses marques de mise en forme (#1130)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const saisie = page.getByRole("textbox", { name: /^Message dans / });
  await saisie.fill("**Réunion** à _10 h_, `salle_b`");
  await saisie.press("Enter");
  const message = derniereLigne(page);
  await expect(message).toContainText("Réunion à 10 h, salle_b");
  await message.getByRole("button", { name: "Répondre en citant" }).focus();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("main").locator(".composer-context .ellipsis")).toHaveText("Réunion à 10 h, salle_b");
  await expect(saisie).toBeFocused();
  await page.keyboard.type("J’y serai.");
  await page.keyboard.press("Enter");
  await expect(derniereLigne(page).locator(".msg-reply-text")).toHaveText("Réunion à 10 h, salle_b");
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
  // Le message ouvre son canal, dans une autre équipe, et y est surligné deux secondes.
  const surlignes = await guetter(page.locator("body"), ".msg.found");
  await message.click();
  await expect(allerA).toBeHidden();
  await expect(titre(page, "#atlas-dev")).toBeVisible();
  await expect.poll(surlignes).toContainEqual(expect.stringContaining("Revue de code ouverte"));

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

test("⌃⌘F, le plein écran du Mac, n'ouvre pas la recherche (#1219)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const fenetre = page.getByRole("dialog", { name: "Rechercher dans #général" });
  await page.keyboard.press("Control+Meta+f");
  await page.keyboard.press("ControlOrMeta+f");
  // Ouverte par la première frappe, la seconde l'aurait refermée.
  await expect(fenetre).toBeVisible();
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
  await fenetre.getByRole("radiogroup", { name: "Thème" }).getByRole("radio", { name: "Système" }).check();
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
  await expect(visionneuse).toContainText(/Julie Moreau · .+ à 09:40 · 86 Ko/);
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

test("fichiers joints : joindre, retirer, envoyer avant le texte, refuser", async ({ page, depart, browserName }) => {
  await ouvrirDemo(page, depart);
  const fichiers = page.getByRole("list", { name: "Fichiers joints" });
  const saisie = page.getByRole("textbox", { name: "Message dans #général" });
  // Le trombone ouvre le choix du système ; une image y gagne son aperçu.
  const [choix] = await Promise.all([
    page.waitForEvent("filechooser"),
    page.getByRole("button", { name: "Joindre un fichier" }).click(),
  ]);
  await choix.setFiles("src-tauri/icons/32x32.png");
  await expect(fichiers.getByRole("listitem")).toHaveCount(1);
  await expect(fichiers.locator("img")).toHaveCount(1);
  await fichiers.getByRole("button", { name: "Retirer 32x32.png" }).click();
  await expect(fichiers).toHaveCount(0);
  await expect(saisie).toBeFocused();

  // Glisser-déposer sur la conversation : le voile, puis les cartes.
  const depot = await page.evaluateHandle(() => {
    const transfert = new DataTransfer();
    transfert.items.add(new File([new Uint8Array(1_258_291)], "compte-rendu.pdf", { type: "application/pdf" }));
    transfert.items.add(new File([new Uint8Array(21 * 1024 * 1024)], "reunion.mp4", { type: "video/mp4" }));
    transfert.items.add(new File(["X5O!P%@AP"], "eicar.com", { type: "application/octet-stream" }));
    return transfert;
  });
  const cible = page.locator(".drop-target");
  await cible.dispatchEvent("dragenter", { dataTransfer: depot });
  await expect(page.locator(".drop-zone")).toHaveText(
    "Déposez les fichiers pour les envoyer dans « #général »20 Mio au plus par fichier",
  );
  await cible.dispatchEvent("drop", { dataTransfer: depot });
  await expect(page.locator(".drop-zone")).toHaveCount(0);
  await expect(fichiers.getByRole("listitem")).toHaveCount(3);
  await expect(fichiers.getByRole("listitem").nth(0)).toContainText("compte-rendu.pdfPDF · 1,2 Mo");
  const tropGros = fichiers.getByRole("listitem").nth(1);
  await expect(tropGros).toContainText("Trop volumineux : 21 Mio");
  await expect(tropGros).toHaveAttribute("title", "20 Mio au plus par fichier");

  // Les fichiers partent d'abord, chacun en événement à part, puis le texte.
  await saisie.fill("Le compte rendu de jeudi");
  const etapes = await guetter(fichiers);
  await page.getByRole("button", { name: "Envoyer" }).click();
  await expect.poll(etapes).toContainEqual(expect.stringContaining("Envoi…"));
  const conversation = page.getByRole("main");
  await expect(conversation.locator(".attachment", { hasText: "compte-rendu.pdf" })).toBeVisible();
  await expect(conversation.getByText("Le compte rendu de jeudi")).toBeVisible();
  const lignes = await conversation.locator(".msg[data-id]").allTextContents();
  const fichier = lignes.findIndex((l) => l.includes("compte-rendu.pdf"));
  expect(fichier).toBeGreaterThanOrEqual(0);
  expect(lignes.findIndex((l) => l.includes("Le compte rendu de jeudi"))).toBeGreaterThan(fichier);
  // Trop volumineux ou refusé par le serveur : la carte reste, en rouge, et le fichier ne part pas.
  await expect(fichiers.locator(".composer-file.error")).toHaveCount(2);
  await expect(fichiers.getByRole("listitem").nth(1)).toContainText("Refusé à l’envoi");
  await expect(conversation.locator(".attachment", { hasText: "eicar.com" })).toHaveCount(0);

  // Une image collée se joint aussi (WebKit ne crée pas d'événement de collage avec des fichiers).
  if (browserName === "chromium") {
    await saisie.evaluate((zone) => {
      const transfert = new DataTransfer();
      transfert.items.add(new File(["png"], "capture.png", { type: "image/png" }));
      zone.dispatchEvent(new ClipboardEvent("paste", { clipboardData: transfert, bubbles: true, cancelable: true }));
    });
    await expect(fichiers.getByRole("listitem").last()).toContainText("capture.png");
  }
});

test("un crayon sur le canal où l'on a laissé un brouillon (#652)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const saisie = page.getByRole("textbox", { name: /^Message dans / });
  await saisie.click();
  await page.keyboard.type("À finir plus tard");
  // Le canal ouvert d'abord : sa ligne dans la liste, avant d'en partir.
  const ligne = page.getByRole("navigation", { name: "Canaux" }).locator(".srow[aria-current='page']");
  const nom = (await ligne.getAttribute("aria-label"))!.split(",")[0];
  await expect(ligne).not.toHaveAccessibleName(/brouillon/);
  await page.getByRole("navigation", { name: "Canaux" }).getByRole("button", { name: "café", exact: true }).click();
  const quittee = page.getByRole("navigation", { name: "Canaux" }).getByRole("button", { name: new RegExp(`^${nom}, brouillon`) });
  await expect(quittee).toBeVisible();
  await expect(quittee.locator("[title='Brouillon']")).toBeVisible();
});

test("⌘ Entrée envoie, Entrée passe à la ligne, avec le réglage (#650)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await page.getByRole("button", { name: /^Mon compte/ }).click();
  await page.getByRole("menuitem", { name: "Apparence" }).click();
  const fenetre = page.getByRole("dialog", { name: "Apparence" });
  await fenetre.getByRole("checkbox", { name: /^Envoyer avec (⌘|Ctrl) \+ Entrée/ }).check();
  await fenetre.getByRole("button", { name: "Terminé" }).click();

  const saisie = page.getByRole("textbox", { name: /^Message dans / });
  await saisie.click();
  await page.keyboard.type("Compte rendu");
  await page.keyboard.press("Enter");
  await page.keyboard.type("- point un");
  await expect(saisie).toHaveValue("Compte rendu\n- point un");
  await expect(page.getByRole("main").locator(".hint")).toHaveText(/^(⌘|Ctrl) \+ Entrée\s: envoyer$/);
  await page.keyboard.press("ControlOrMeta+Enter");
  await expect(saisie).toHaveValue("");
  await expect(derniereLigne(page)).toContainText("point un");
});

test("aller au message depuis un résultat de recherche (#614)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await page.keyboard.press("ControlOrMeta+k");
  await page.keyboard.type("migration");
  await page.keyboard.press("ControlOrMeta+Enter");
  const panneau = page.getByRole("complementary", { name: "Recherche" });
  const resultat = panneau.locator(".result").first();
  await expect(resultat).toBeVisible();
  const signales = await guetter(page.locator("body"), ".msg.found");
  await resultat.click();
  // Le message s'ouvre au milieu de l'écran, avec le focus, signalé deux secondes.
  await expect.poll(async () => (await signales()).length).toBeGreaterThan(0);
  await expect(page.locator(".msg:focus")).toBeInViewport();
  await expect(page.locator(".msg.found")).toHaveCount(0);
});

test("« Ne pas déranger » pendant une heure, puis l'arrêter (#645)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const compte = page.getByRole("button", { name: /^Mon compte/ });
  await compte.click();
  await page.getByRole("menuitem", { name: "Ne pas déranger…" }).click();
  const fenetre = page.getByRole("dialog", { name: "Ne pas déranger" });
  await fenetre.getByRole("button", { name: "1 heure" }).click();
  await expect(fenetre).toBeHidden();
  // La marque sur l'avatar, et l'heure de fin dans le nom du bouton.
  await expect(compte).toHaveAccessibleName(/^Mon compte, ne pas déranger jusqu’à (demain )?\d\d:\d\d$/);
  await expect(compte.locator(".rail-me-quiet")).toBeVisible();

  await compte.click();
  await page.getByRole("menuitem", { name: "Arrêter « Ne pas déranger »" }).click();
  await expect(compte).toHaveAccessibleName("Mon compte");
  await expect(compte.locator(".rail-me-quiet")).toHaveCount(0);
});

test("« Me le rappeler » : programmer un rappel, le voir, l'annuler (#661)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const message = page.getByRole("main").locator(".msg[data-id]").last();
  await message.hover();
  await message.getByRole("button", { name: "Plus d’actions" }).click();
  await page.getByRole("menu", { name: "Actions du message" }).getByRole("menuitem", { name: "Me le rappeler…" }).click();
  const fenetre = page.getByRole("dialog", { name: "Me le rappeler" });
  await fenetre.getByRole("button", { name: "Dans 1 heure" }).click();
  await expect(fenetre).toBeHidden();

  await page.getByRole("navigation", { name: "Canaux" }).getByRole("button", { name: /^Rappels/ }).click();
  const panneau = page.getByRole("complementary", { name: "Rappels" });
  const rappel = panneau.getByRole("listitem");
  await expect(rappel).toHaveCount(1);
  await expect(rappel).toContainText(/Rappel (demain )?à \d\d:\d\d/);
  // « Reporter… » (#2004) rouvre la fenêtre des heures, et le focus revient au rappel. Au clavier :
  // dans WebKit, un clic ne donne pas le focus à un bouton.
  await rappel.getByRole("button", { name: /^Reporter…/ }).press("Enter");
  await fenetre.getByRole("button", { name: "Demain à 9 h" }).press("Enter");
  await expect(fenetre).toBeHidden();
  await expect(page.locator(".live-region")).toHaveText("Rappel reporté demain à 09:00.");
  await expect(rappel).toHaveCount(1);
  await expect(rappel).toContainText("Rappel demain à 09:00");
  await expect(rappel.getByRole("button", { name: /^Reporter…/ })).toBeFocused();
  await rappel.getByRole("button", { name: /^Annuler le rappel/ }).click();
  await expect(panneau.getByRole("listitem")).toHaveCount(0);
  await expect(page.locator(".live-region")).toHaveText("Rappel annulé.");
  await expect(panneau).toContainText("Aucun rappel");
});

test("filtres de recherche tapés : de:, avec suggestions et pastille (#670)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await page.keyboard.press("ControlOrMeta+k");
  await page.keyboard.type("migration");
  await page.keyboard.press("ControlOrMeta+Enter");
  const panneau = page.getByRole("complementary", { name: "Recherche" });
  const champ = panneau.getByRole("searchbox");
  await champ.press("End");
  await page.keyboard.type(" de:");
  const suggestions = panneau.getByRole("list", { name: "Suggestions" });
  await expect(suggestions.getByRole("button").first()).toBeVisible();
  const personne = ((await suggestions.getByRole("button").first().textContent()) ?? "").trim();
  await suggestions.getByRole("button").first().click();
  // Le filtre quitte le champ et devient la pastille « De ».
  await expect(champ).toHaveValue("migration");
  await expect(panneau.getByRole("group", { name: "Filtres de la recherche" })).toContainText(personne);
  // Le champ reprend le focus, curseur à la fin : on continue d'écrire sans recliquer.
  await expect(champ).toBeFocused();

  // avant: un jour, Entrée : une pastille qu'un clic retire.
  await page.keyboard.type(" avant:2099-01-01");
  await page.keyboard.press("Enter");
  const pastille = panneau.getByRole("button", { name: /^Avant le .*, retirer ce filtre$/ });
  await expect(pastille).toBeVisible();
  await pastille.click();
  await expect(pastille).toHaveCount(0);
});

test("« Fichiers » : trouver un fichier par un mot de son nom, dans tous les canaux (#1829)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  // Un autre canal que celui du fichier.
  await page.getByRole("navigation", { name: "Canaux" }).getByRole("button", { name: "café", exact: true }).click();
  await expect(titre(page, "#café")).toBeVisible();
  await page.keyboard.press("ControlOrMeta+k");
  // Dans le nom seul : la légende dit « plan de bascule ».
  await page.keyboard.type("plan-de");
  await page.keyboard.press("ControlOrMeta+Enter");
  const panneau = page.getByRole("complementary", { name: "Recherche" });
  const choix = panneau.getByRole("group", { name: "Chercher" });
  await expect(choix.getByRole("button", { name: "Messages" })).toHaveAttribute("aria-pressed", "true");
  await choix.getByRole("button", { name: "Fichiers" }).click();
  await expect(choix.getByRole("button", { name: "Fichiers" })).toHaveAttribute("aria-pressed", "true");
  await expect(panneau.getByRole("searchbox", { name: "Rechercher un fichier" })).toHaveValue("plan-de");

  const trouves = panneau.getByRole("list", { name: "Fichiers trouvés" }).getByRole("listitem");
  await expect(trouves).toHaveCount(1);
  await expect(trouves).toContainText("plan-de-bascule.png");
  await expect(panneau.getByText("1 fichier", { exact: true }).first()).toBeVisible();
  // Le clic mène au message, dans son canal ; rien ne se télécharge ni ne s'ouvre en grand.
  await trouves.getByRole("button").click();
  await expect(titre(page, "#café")).toBeHidden();
  await expect(page.locator(".msg.found")).toContainText("plan-de-bascule.png");

  // « Mentions de moi » ne porte que sur des messages : le choix s'efface.
  await panneau.getByRole("button", { name: "Mentions de moi" }).click();
  await expect(page.getByRole("group", { name: "Chercher" })).toHaveCount(0);
});

test("vue « Brouillons » : retrouver un message commencé, puis le supprimer (#662)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const saisie = page.getByRole("textbox", { name: /^Message dans / });
  await saisie.click();
  await page.keyboard.type("Brouillon à reprendre");
  await page.getByRole("navigation", { name: "Canaux" }).getByRole("button", { name: "café", exact: true }).click();

  await page.getByRole("navigation", { name: "Canaux" }).getByRole("button", { name: /^Brouillons/ }).click();
  const panneau = page.getByRole("complementary", { name: "Brouillons" });
  const brouillon = panneau.getByRole("listitem").filter({ hasText: "Brouillon à reprendre" });
  await expect(brouillon).toHaveCount(1);
  await brouillon.getByRole("button", { name: /^Supprimer le brouillon/ }).click();
  await expect(panneau.getByRole("listitem")).toHaveCount(0);
  await expect(panneau).toContainText("Aucun brouillon");
});

test("vue « Brouillons » : aucun nom, même long, ni l’heure ne passe sous la corbeille (#1869)", async ({ page, depart }) => {
  // Des noms de plus en plus longs : l'un ou l'autre finit toujours au bord du volet.
  await page.addInitScript(() => {
    const brouillons = Array.from({ length: 12 }, (_, i) => ({
      person: { userId: `@essai${i}:exemple.fr`, name: `Camille ${"Exemple-".repeat(i)}Dupont`, avatar: null, email: null, external: false },
      text: "Bonjour",
    }));
    if (!sessionStorage.getItem("alpaga.demo.directDrafts"))
      sessionStorage.setItem("alpaga.demo.directDrafts", JSON.stringify(brouillons));
  });
  await ouvrirDemo(page, depart);
  const ouvrir = canaux(page).getByRole("button", { name: /^Brouillons/ });
  const lignes = page.getByRole("complementary", { name: "Brouillons" }).getByRole("listitem");
  await ouvrir.click();
  await expect(lignes).toHaveCount(12);
  // Repris à l'instant, un brouillon dit aussi son heure.
  await lignes.filter({ hasText: "Camille Exemple-Exemple-Dupont" }).getByRole("button").first().click();
  await page.getByRole("textbox", { name: /^Message/ }).first().press("End");
  await page.keyboard.type(" à vous");
  if (!(await lignes.first().isVisible())) await ouvrir.click();
  await expect(lignes.filter({ hasText: "à l’instant" })).toHaveCount(1);

  for (const largeur of [1440, 1100, 800, 600]) {
    await page.setViewportSize({ width: largeur, height: 900 });
    const dessous = await lignes.evaluateAll((items) =>
      items.flatMap((item) => {
        const corbeille = item.querySelector(".icon-btn")!.getBoundingClientRect();
        const texte = document.createRange();
        texte.selectNodeContents(item.querySelector(".result-where")!);
        return [...texte.getClientRects()].some(
          (r) => r.right > corbeille.left && r.left < corbeille.right && r.bottom > corbeille.top && r.top < corbeille.bottom,
        )
          ? [item.textContent]
          : [];
      }),
    );
    expect(dessous, `fenêtre de ${largeur} px`).toEqual([]);
  }
});
