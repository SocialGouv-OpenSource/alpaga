// « Notifications de #canal » (#500) : la fenêtre qui explique les quatre niveaux de
// notification d'un canal, et où l'on ignore les mentions de tout le canal (@room). Elle s'ouvre par le menu du titre du canal, ou par le menu d'une
// rangée de la colonne de gauche, sans ouvrir le canal. Chaque choix part aussitôt ; aux
// flèches, seul le niveau où l'on s'arrête est envoyé. La note du bas dit ce que fait cet
// ordinateur et mène à ses réglages.
import type { Locator, Page } from "@playwright/test";
import { contrastesFaibles, expect, focusAuClavier, focusDans, ouvrirDemo, sansNom, test } from "../outils";

const canaux = (page: Page) => page.getByRole("navigation", { name: "Canaux" });
const titreDuCanal = (page: Page, nom: string) => page.getByRole("main").getByRole("button", { name: nom, exact: true });
const niveau = (fenetre: Locator, nom: string) => fenetre.getByRole("radio", { name: nom, exact: true });
/** Région d'état de l'app : ce qui s'y écrit est dit par les lecteurs d'écran. */
const etat = (page: Page) => page.locator('.live-region[role="status"]');

/** La case « ignorer @room » de la fenêtre. */
const sansRoom = (fenetre: Locator) =>
  fenetre.getByRole("checkbox", { name: "Ignorer les mentions de tout le canal (@room)", exact: true });
const SANS_ROOM =
  "Un message adressé à tout le canal compte comme un message ordinaire. Les mentions de votre nom vous préviennent toujours.";

/** Opacité vue à l'écran : celle de l'élément, multipliée par celles de ses ancêtres. */
const opacite = (element: Locator) =>
  element.evaluate((el) => {
    let vue = 1;
    for (let e: Element | null = el; e; e = e.parentElement) vue *= Number(getComputedStyle(e).opacity);
    return vue;
  });

const NIVEAUX = ["Par défaut", "Tous les messages", "Mentions et mots-clés", "Aucune : mettre en sourdine"];

/** Ouvre la fenêtre par le menu du titre du canal ouvert, à la souris. */
async function parLeTitre(page: Page, canal: string) {
  await titreDuCanal(page, canal).click();
  await page.getByRole("menuitem", { name: "Préférences de notification…", exact: true }).click();
  const fenetre = page.getByRole("dialog", { name: `Notifications de ${canal}`, exact: true });
  await expect(fenetre).toBeVisible();
  return fenetre;
}

/** Ouvre la fenêtre par le menu « … » d'une rangée de la colonne de gauche, au clavier. */
async function parLaRangee(page: Page, nom: string, suivant: string, precedent: string) {
  const bouton = canaux(page).getByRole("button", { name: `Options de ${nom}`, exact: true });
  await focusAuClavier(page, bouton, suivant, precedent);
  await page.keyboard.press("Enter");
  const menu = page.getByRole("menu", { name: `Canal ${nom}`, exact: true });
  await expect(menu).toBeVisible();
  await menu.getByRole("menuitem", { name: "Notifications…", exact: true }).focus();
  await page.keyboard.press("Enter");
  return bouton;
}

test("menu du titre du canal : les quatre choix rapides restent, la fenêtre s'ouvre et rend le focus", async ({
  page,
  depart,
  suivant,
  precedent,
}) => {
  await ouvrirDemo(page, depart);
  const bouton = titreDuCanal(page, "#général");
  await focusAuClavier(page, bouton, suivant, precedent);
  await page.keyboard.press("Enter");
  const menu = page.getByRole("menu", { name: "Canal #général" });
  // Les choix rapides, puis l'entrée de la fenêtre, dans le même groupe « Notifications ».
  const groupe = menu.getByRole("group", { name: "Notifications" });
  await expect(groupe.getByRole("menuitemradio")).toHaveText(["Par défaut", "Tous les messages", "Mentions et mots-clés", "Aucune"]);
  const entree = groupe.getByRole("menuitem", { name: "Préférences de notification…", exact: true });
  await entree.focus();
  await page.keyboard.press("Enter");

  const fenetre = page.getByRole("dialog", { name: "Notifications de #général", exact: true });
  await expect(fenetre).toBeVisible();
  await expect(fenetre.getByRole("heading", { level: 2 })).toHaveText("Notifications de #général");
  await expect(fenetre.getByText("Pour ce canal, sur tous vos appareils et dans Tchap web")).toBeVisible();
  expect(await focusDans(fenetre)).toBe(true);
  expect(await sansNom(fenetre)).toEqual([]);

  // De vrais boutons radio, dans un groupe nommé ; chacun a son explication pour description.
  const prevenir = fenetre.getByRole("group", { name: "Me prévenir" });
  await expect(prevenir.getByRole("radio")).toHaveCount(4);
  for (const nom of NIVEAUX) await expect(niveau(prevenir, nom)).toBeVisible();
  await expect(niveau(fenetre, "Par défaut")).toBeChecked();
  await expect(niveau(fenetre, "Par défaut")).toHaveAccessibleDescription("Dans un canal : les mentions et vos mots-clés.");
  await expect(niveau(fenetre, "Aucune : mettre en sourdine")).toHaveAccessibleDescription(
    "Ni notification ni non-lu : le canal passe en retrait dans la liste. Une mention de votre nom garde sa pastille rouge.",
  );
  await expect(fenetre.getByText("Chaque choix est enregistré aussitôt.")).toBeVisible();
  // La case @room, hors du groupe, avec son explication pour description.
  await expect(fenetre.getByRole("checkbox")).toHaveCount(1);
  await expect(sansRoom(fenetre)).not.toBeChecked();
  await expect(sansRoom(fenetre)).toHaveAccessibleDescription(SANS_ROOM);

  // Ordre de Tab : Fermer, le groupe (un seul arrêt), la case @room, le lien de la note,
  // Terminé, puis retour.
  await expect(fenetre.getByRole("button", { name: "Fermer" })).toBeFocused();
  await page.keyboard.press(suivant);
  await expect(niveau(fenetre, "Par défaut")).toBeFocused();
  await page.keyboard.press(suivant);
  await expect(sansRoom(fenetre)).toBeFocused();
  await page.keyboard.press(suivant);
  await expect(fenetre.getByRole("button", { name: "Notifications de cet ordinateur…" })).toBeFocused();
  await page.keyboard.press(suivant);
  await expect(fenetre.getByRole("button", { name: "Terminé" })).toBeFocused();
  await page.keyboard.press(suivant);
  await expect(fenetre.getByRole("button", { name: "Fermer" })).toBeFocused();

  await page.keyboard.press("Escape");
  await expect(fenetre).toBeHidden();
  await expect(bouton).toBeFocused();
});

test("menu d'une rangée : on règle un canal sans l'ouvrir, le choix est dit et le focus revient", async ({
  page,
  depart,
  suivant,
  precedent,
}) => {
  await ouvrirDemo(page, depart);
  const bouton = await parLaRangee(page, "café", suivant, precedent);
  const fenetre = page.getByRole("dialog", { name: "Notifications de #café", exact: true });
  await expect(fenetre).toBeVisible();
  // Le canal ouvert n'a pas changé.
  await expect(page.getByRole("heading", { level: 1, name: "#général" })).toBeVisible();
  await expect(etat(page)).toHaveText("");

  await niveau(fenetre, "Aucune : mettre en sourdine").check();
  await expect(niveau(fenetre, "Aucune : mettre en sourdine")).toBeChecked();
  await expect(niveau(fenetre, "Par défaut")).not.toBeChecked();
  // La liste suit aussitôt : cloche barrée, et le nom de la rangée le dit.
  await expect(canaux(page).getByRole("button", { name: "café, notifications coupées", exact: true })).toBeVisible();
  // Enregistré : dit dans la région d'état, sans rien afficher de plus.
  await expect(etat(page)).toHaveText("Notifications de #café : aucune, en sourdine");
  await expect(page.locator(".toast")).toHaveCount(0);
  await expect(fenetre.getByRole("alert")).toHaveCount(0);

  await fenetre.getByRole("button", { name: "Terminé" }).click();
  await expect(fenetre).toBeHidden();
  await expect(bouton).toBeFocused();

  // Rouverte : le choix est retenu. Le menu rapide du canal dit la même chose.
  await parLaRangee(page, "café", suivant, precedent);
  await expect(niveau(fenetre, "Aucune : mettre en sourdine")).toBeChecked();
  await page.keyboard.press("Escape");
  await canaux(page).getByRole("button", { name: "café, notifications coupées", exact: true }).click();
  await titreDuCanal(page, "#café").click();
  await expect(page.getByRole("menuitemradio", { name: "Aucune", exact: true })).toHaveAttribute("aria-checked", "true");
});

/** Arrête l'horloge de la page : les minuteries (délai d'envoi, réponse de la démo) n'avancent qu'avec `passer`. */
async function arreterLHorloge(page: Page) {
  await page.clock.pauseAt(new Date(Date.now() + 2000));
}
/** Fait passer `ms` par pas de 100 ms : entre deux pas, la page finit son travail. */
async function passer(page: Page, ms: number) {
  for (let reste = ms; reste > 0; reste -= 100) await page.clock.runFor(100);
}

test("aux flèches, seul le niveau où l'on s'arrête est envoyé, 400 ms après le dernier pas", async ({ page, depart }) => {
  await page.clock.install();
  await ouvrirDemo(page, depart);
  const fenetre = await parLeTitre(page, "#général");
  const enSourdine = canaux(page).getByRole("button", { name: "général, notifications coupées", exact: true });
  // WebKit ne boucle pas du premier bouton radio au dernier : on part du troisième.
  await niveau(fenetre, "Mentions et mots-clés").focus();
  await arreterLHorloge(page);
  // ↓ : la sourdine. Elle se voit dans la fenêtre…
  await page.keyboard.press("ArrowDown");
  await expect(niveau(fenetre, "Aucune : mettre en sourdine")).toBeChecked();
  // … mais rien n'est parti : la liste ne change pas, rien n'est dit.
  await passer(page, 300);
  await expect(enSourdine).toHaveCount(0);
  await expect(etat(page)).toHaveText("");
  // Un pas de plus repousse l'envoi : 600 ms après le premier, la sourdine n'est jamais partie.
  await page.keyboard.press("ArrowUp");
  await expect(niveau(fenetre, "Mentions et mots-clés")).toBeChecked();
  await expect(niveau(fenetre, "Mentions et mots-clés")).toBeFocused();
  await passer(page, 300);
  await expect(enSourdine).toHaveCount(0);
  await expect(etat(page)).toHaveText("");
  // 400 ms après le dernier pas : envoyé une fois, et dit.
  await passer(page, 1000);
  await expect(etat(page)).toHaveText("Notifications de #général : mentions et mots-clés");
  await expect(enSourdine).toHaveCount(0);
  await expect(niveau(fenetre, "Mentions et mots-clés")).toBeChecked();
  await expect(niveau(fenetre, "Mentions et mots-clés")).toBeFocused();
});

test("fenêtre fermée pendant le délai : le dernier choix part quand même", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const fenetre = await parLeTitre(page, "#général");
  await niveau(fenetre, "Mentions et mots-clés").focus();
  await page.keyboard.press("ArrowDown");
  await expect(niveau(fenetre, "Aucune : mettre en sourdine")).toBeChecked();
  await page.keyboard.press("Escape");
  await expect(fenetre).toBeHidden();
  await expect(canaux(page).getByRole("button", { name: "général, notifications coupées", exact: true })).toBeVisible();
});

test("message direct : « conversation », et « Par défaut » y vaut tous les messages", async ({
  page,
  depart,
  suivant,
  precedent,
}) => {
  await ouvrirDemo(page, depart);
  await parLaRangee(page, "Karim Benali", suivant, precedent);
  const fenetre = page.getByRole("dialog", { name: "Notifications de Karim Benali", exact: true });
  await expect(fenetre).toBeVisible();
  await expect(fenetre.getByText("Pour cette conversation, sur tous vos appareils et dans Tchap web")).toBeVisible();
  await expect(niveau(fenetre, "Par défaut")).toHaveAccessibleDescription("Dans un message direct : tous les messages.");
  await expect(niveau(fenetre, "Aucune : mettre en sourdine")).toHaveAccessibleDescription(
    "Ni notification ni non-lu : la conversation passe en retrait dans la liste.",
  );
  await expect(fenetre.getByRole("checkbox")).toHaveCount(0);
});

test("ignorer @room : enregistré aussitôt, gardé d'un niveau à l'autre, sans objet en sourdine", async ({
  page,
  depart,
  suivant,
}) => {
  await ouvrirDemo(page, depart);
  let fenetre = await parLeTitre(page, "#général");
  // Au clavier : Espace coche la case.
  await niveau(fenetre, "Par défaut").focus();
  await page.keyboard.press(suivant);
  await expect(sansRoom(fenetre)).toBeFocused();
  await page.keyboard.press("Space");
  await expect(sansRoom(fenetre)).toBeChecked();
  await expect(etat(page)).toHaveText("Notifications de #général : mentions de tout le canal ignorées");
  await expect(page.locator(".toast")).toHaveCount(0);
  await expect(sansRoom(fenetre)).toBeFocused();

  // Un autre niveau : la case reste cochée.
  await niveau(fenetre, "Tous les messages").check();
  await expect(etat(page)).toHaveText("Notifications de #général : tous les messages");
  await expect(sansRoom(fenetre)).toBeChecked();
  // Le réglage est celui du canal : il se retrouve à la réouverture.
  await fenetre.getByRole("button", { name: "Terminé" }).click();
  fenetre = await parLeTitre(page, "#général");
  await expect(niveau(fenetre, "Tous les messages")).toBeChecked();
  await expect(sansRoom(fenetre)).toBeChecked();

  // En sourdine : sans objet. La case est décochée et inactive, mais reste atteignable au
  // clavier, et dit pourquoi.
  await niveau(fenetre, "Aucune : mettre en sourdine").check();
  await expect(sansRoom(fenetre)).not.toBeChecked();
  await expect(sansRoom(fenetre)).toHaveAttribute("aria-disabled", "true");
  await expect(sansRoom(fenetre)).toHaveJSProperty("disabled", false);
  await expect(sansRoom(fenetre)).toHaveAccessibleDescription("Sans objet : le canal est en sourdine.");
  // La case et son libellé s'estompent ; la phrase qui dit pourquoi garde sa couleur.
  const raison = fenetre.getByText("Sans objet : le canal est en sourdine.");
  expect(await opacite(raison)).toBe(1);
  expect(await opacite(sansRoom(fenetre))).toBeLessThan(1);
  expect(await opacite(fenetre.getByText("Ignorer les mentions de tout le canal (@room)"))).toBeLessThan(1);
  expect(await contrastesFaibles(page, "#notify-room-desc")).toEqual([]);
  await sansRoom(fenetre).focus();
  await page.keyboard.press("Space");
  await expect(sansRoom(fenetre)).not.toBeChecked();
  await expect(fenetre.getByRole("alert")).toHaveCount(0);

  // La sourdine levée, la case redevient active, décochée : le réglage ne lui survit pas.
  await niveau(fenetre, "Par défaut").check();
  await expect(sansRoom(fenetre)).not.toHaveAttribute("aria-disabled");
  await expect(sansRoom(fenetre)).toHaveAccessibleDescription(SANS_ROOM);
  await expect(etat(page)).toHaveText("Notifications de #général : par défaut");
  await expect(sansRoom(fenetre)).not.toBeChecked();

  // Recochée, puis décochée.
  await sansRoom(fenetre).check();
  await expect(etat(page)).toHaveText("Notifications de #général : mentions de tout le canal ignorées");
  await sansRoom(fenetre).uncheck();
  await expect(etat(page)).toHaveText("Notifications de #général : mentions de tout le canal rétablies");
});

test("ignorer @room, refus de Tchap : la case revient, l'erreur s'affiche dans la fenêtre", async ({ page, depart }) => {
  await ouvrirDemo(page, `${depart}${depart.includes("?") ? "&" : "?"}refus-notifications`);
  const fenetre = await parLeTitre(page, "#général");
  await sansRoom(fenetre).focus();
  await page.keyboard.press("Space");
  await expect(fenetre.getByRole("alert")).toHaveText(
    "Réglage de @room impossible : Tchap ne répond pas. Votre choix précédent est conservé.",
  );
  await expect(sansRoom(fenetre)).not.toBeChecked();
  await expect(sansRoom(fenetre)).toBeFocused();
  await expect(page.locator(".toast")).toHaveCount(0);
  await expect(etat(page)).toHaveText("");
});

test("refus de Tchap : le choix revient, l'erreur s'affiche dans la fenêtre, le focus ne bouge pas", async ({
  page,
  depart,
}) => {
  await page.clock.install();
  await ouvrirDemo(page, `${depart}${depart.includes("?") ? "&" : "?"}refus-notifications`);
  const fenetre = await parLeTitre(page, "#général");
  const erreur = fenetre.getByRole("alert");
  // Au clavier : dans WebKit sur Mac, un clic ne donne pas le focus à un bouton radio.
  await niveau(fenetre, "Par défaut").focus();
  await arreterLHorloge(page);
  await page.keyboard.press("ArrowDown");
  await expect(niveau(fenetre, "Tous les messages")).toBeChecked();
  await passer(page, 1000);
  await expect(erreur).toHaveText(
    "Réglage des notifications impossible : Tchap ne répond pas. Votre choix précédent est conservé.",
  );
  await expect(niveau(fenetre, "Par défaut")).toBeChecked();
  await expect(niveau(fenetre, "Tous les messages")).not.toBeChecked();
  await expect(niveau(fenetre, "Tous les messages")).toBeFocused();
  // L'erreur est dans la fenêtre, pas dans le message bref de l'app ; rien n'est dit « enregistré ».
  await expect(page.locator(".toast")).toHaveCount(0);
  await expect(etat(page)).toHaveText("");
  // Un nouveau choix efface l'erreur, jusqu'à la réponse suivante.
  await page.keyboard.press("ArrowDown");
  await expect(niveau(fenetre, "Mentions et mots-clés")).toBeChecked();
  await expect(erreur).toHaveCount(0);
  await passer(page, 1000);
  await expect(erreur).toHaveText(/^Réglage des notifications impossible/);
  await expect(niveau(fenetre, "Par défaut")).toBeChecked();
});

for (const theme of ["light", "dark"] as const) {
  test.describe(theme === "light" ? "clair" : "sombre", () => {
    test.use({ colorScheme: theme });

    test("note de l'ordinateur : son état, puis l'alerte quand ses notifications sont coupées ; tout est lisible", async ({
      page,
      depart,
    }) => {
      await ouvrirDemo(page, depart);
      let fenetre = await parLeTitre(page, "#général");
      await expect(fenetre.getByText("Sur cet ordinateur : bannières activées, avec le son.")).toBeVisible();
      expect(await contrastesFaibles(page, '[role="dialog"]')).toEqual([]);

      // Le lien mène à la fenêtre « Notifications » de l'ordinateur, qui remplace celle du canal.
      await fenetre.getByRole("button", { name: "Notifications de cet ordinateur…" }).click();
      const ordinateur = page.getByRole("dialog", { name: "Notifications", exact: true });
      await expect(ordinateur).toBeVisible();
      await expect(fenetre).toBeHidden();
      await ordinateur.getByRole("checkbox", { name: /^Jouer un son/ }).uncheck();
      await page.keyboard.press("Escape");
      fenetre = await parLeTitre(page, "#général");
      await expect(fenetre.getByText("Sur cet ordinateur : bannières activées, sans le son.")).toBeVisible();

      // Notifications coupées sur l'ordinateur : la note passe en alerte, avec son icône.
      await fenetre.getByRole("button", { name: "Notifications de cet ordinateur…" }).click();
      await ordinateur.getByRole("checkbox", { name: /^Me prévenir des messages qui me concernent/ }).uncheck();
      await page.keyboard.press("Escape");
      fenetre = await parLeTitre(page, "#général");
      const alerte = fenetre.locator(".note.warn");
      await expect(alerte).toContainText(
        "Les notifications sont coupées sur cet ordinateur : ce canal ne vous y préviendra pas.",
      );
      await expect(alerte.locator("svg")).toBeVisible();
      expect(await contrastesFaibles(page, '[role="dialog"]')).toEqual([]);
      await alerte.getByRole("button", { name: "Les rétablir…" }).click();
      await expect(ordinateur).toBeVisible();
    });
  });
}
