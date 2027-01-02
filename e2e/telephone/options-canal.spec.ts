// Options d'un canal au téléphone (#985), en mode démo : la feuille « Options du canal »
// s'ouvre en touchant le nom du canal, ou par un appui long sur sa rangée dans la liste.
// « Fichiers du canal » (#698), « Marquer comme lu » (#498) et « Quitter le canal » (#604)
// n'y avaient aucun essai ; « Notifications » a le sien (feuille-notifications.spec.ts).
import type { Page } from "@playwright/test";
import { appuiLong, expect, ouvrirDemo, test } from "../outils";

const ecranCanaux = (page: Page) => page.getByRole("region", { name: "Canaux" });
const rangee = (page: Page, nom: string) => ecranCanaux(page).getByRole("button", { name: new RegExp(`^${nom}(,|$)`) });
const options = (page: Page) => page.getByRole("dialog", { name: "Options du canal" });
const fichiers = (page: Page) => page.getByRole("complementary", { name: "Fichiers" });
const epingles = (page: Page) => page.getByRole("complementary", { name: "Messages épinglés" });

async function ouvrirCanal(page: Page, nom: string) {
  await rangee(page, nom).tap();
  const canal = page.getByRole("region", { name: `#${nom}`, exact: true });
  await expect(canal).toBeVisible();
  return canal;
}

/** Les options d'un canal sans l'ouvrir : appui long sur sa rangée, une fois la liste immobile. */
async function optionsDepuisLaListe(page: Page, nom: string) {
  await appuiLong(page, rangee(page, nom));
  await expect(options(page)).toBeVisible();
  await page.mouse.up();
  return options(page);
}

/** Retient dans la page ce que l'app ouvre dans le navigateur : en mode démo, `window.open`. */
async function noterLesOuvertures(page: Page) {
  await page.addInitScript(() => {
    const w = window as unknown as { __ouverts: string[]; open: (url?: string | URL) => Window | null };
    w.__ouverts = [];
    w.open = (url?: string | URL) => {
      w.__ouverts.push(String(url));
      return null;
    };
  });
}
const ouvertures = (page: Page) => page.evaluate(() => (window as unknown as { __ouverts: string[] }).__ouverts);

test("toucher le nom du canal, « Fichiers du canal » : ses fichiers, les plus récents d'abord, filtrés par genre ; le retour du système rend le canal (#985)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  const canal = await ouvrirCanal(page, "support-utilisateurs");
  await canal.getByRole("button", { name: /^#support-utilisateurs/ }).tap();
  // La feuille rappelle le canal et sa description.
  await expect(options(page)).toContainText("#support-utilisateurs");
  await expect(options(page)).toContainText("Questions des agents sur leurs outils");
  await options(page).getByRole("button", { name: "Fichiers du canal" }).tap();
  await expect(options(page)).toBeHidden();

  // Les fichiers recouvrent le canal, les plus récents d'abord.
  const lignes = fichiers(page).getByRole("listitem");
  await expect(fichiers(page).getByRole("heading", { level: 1, name: "Fichiers" })).toBeVisible();
  await expect(fichiers(page).getByRole("status")).toContainText("4 fichiers.");
  await expect(lignes).toHaveCount(4);
  await expect(lignes.first()).toContainText("suivi-canaux.xlsm");
  await expect(lignes.first()).toContainText("Thomas Girard");
  await expect(lignes.last()).toContainText("plan-de-bascule.png");
  await expect(canal).toHaveAttribute("inert", "");

  const afficher = fichiers(page).getByRole("group", { name: "Afficher" });
  await afficher.getByRole("button", { name: "Documents" }).tap();
  await expect(afficher.getByRole("button", { name: "Documents" })).toHaveAttribute("aria-pressed", "true");
  await expect(lignes).toHaveCount(3);
  await expect(fichiers(page)).not.toContainText("plan-de-bascule.png");
  await afficher.getByRole("button", { name: "Images" }).tap();
  await expect(lignes).toHaveCount(1);
  await expect(lignes.first().getByRole("button", { name: "Voir plan-de-bascule.png" })).toBeVisible();

  await page.goBack();
  await expect(fichiers(page)).toBeHidden();
  await expect(canal).toBeVisible();
  await expect(canal).not.toHaveAttribute("inert", /.*/);
});

test("depuis la liste, appui long sur un canal : « Fichiers du canal » l'ouvre, ses fichiers par-dessus (#985)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await (await optionsDepuisLaListe(page, "support-utilisateurs")).getByRole("button", { name: "Fichiers du canal" }).tap();
  await expect(fichiers(page).getByRole("listitem")).toHaveCount(4);
  // Le canal s'est ouvert sous ses fichiers : « Fermer le panneau » y mène.
  await fichiers(page).getByRole("button", { name: "Fermer le panneau" }).tap();
  await expect(fichiers(page)).toBeHidden();
  await expect(page.getByRole("region", { name: "#support-utilisateurs", exact: true })).toBeVisible();
});

test("« Messages épinglés » : depuis le canal, leur liste, la plus récente d'abord ; depuis la liste, le canal s'ouvre dessous (#957)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  const canal = await ouvrirCanal(page, "migration-tchap");
  await canal.getByRole("button", { name: /^#migration-tchap/ }).tap();
  await options(page).getByRole("button", { name: "Messages épinglés" }).tap();
  await expect(options(page)).toBeHidden();

  // Le panneau recouvre le canal, comme les fichiers ; le plus récent en haut.
  const lignes = epingles(page).getByRole("listitem");
  await expect(epingles(page).getByRole("heading", { level: 1, name: "Messages épinglés" })).toBeVisible();
  await expect(lignes).toHaveCount(2);
  await expect(lignes.first()).toContainText("Le plan détaillé est dans Docs");
  await expect(lignes.last()).toContainText("Réunion Visio du canal");
  await expect(canal).toHaveAttribute("inert", "");
  await page.goBack();
  await expect(epingles(page)).toBeHidden();
  await expect(canal).not.toHaveAttribute("inert", /.*/);

  // Depuis la liste : le canal s'ouvre sous le panneau ; « Fermer le panneau » y mène.
  await canal.getByRole("button", { name: "Retour aux canaux" }).tap();
  await expect(canal).toBeHidden();
  await (await optionsDepuisLaListe(page, "migration-tchap")).getByRole("button", { name: "Messages épinglés" }).tap();
  await expect(epingles(page).getByRole("listitem")).toHaveCount(2);
  await epingles(page).getByRole("button", { name: "Fermer le panneau" }).tap();
  await expect(epingles(page)).toBeHidden();
  await expect(page.getByRole("region", { name: "#migration-tchap", exact: true })).toBeVisible();
});

test("un canal sans fichier le dit, au lieu d'une liste vide (#985)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await (await optionsDepuisLaListe(page, "général")).getByRole("button", { name: "Fichiers du canal" }).tap();
  await expect(fichiers(page).getByRole("status")).toContainText("0 fichier.");
  await expect(fichiers(page)).toContainText("Aucun fichier trouvé dans ce canal.");
  await expect(fichiers(page).getByRole("list")).toHaveCount(0);
});

test("« Marquer comme lu » depuis la liste : le canal perd son nombre sans s'ouvrir, et sa feuille propose l'inverse (#985)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await expect(rangee(page, "annonces")).toHaveAccessibleName("annonces, 1 non lu");
  await (await optionsDepuisLaListe(page, "annonces")).getByRole("button", { name: "Marquer comme lu", exact: true }).tap();
  await expect(options(page)).toBeHidden();
  await expect(rangee(page, "annonces")).toHaveAccessibleName("annonces");
  // Lu sans être ouvert : la liste est toujours à l'écran, et les autres canaux n'ont pas changé.
  await expect(page.locator(".m-channel")).toHaveCount(0);
  await expect(rangee(page, "support-utilisateurs")).toHaveAccessibleName("support-utilisateurs, 2 non lus");

  const feuille = await optionsDepuisLaListe(page, "annonces");
  await expect(feuille.getByRole("button", { name: "Marquer comme lu", exact: true })).toHaveCount(0);
  await feuille.getByRole("button", { name: "Marquer comme non lu" }).tap();
  await expect(rangee(page, "annonces")).toHaveAccessibleName("annonces, non lu");
});

test("« Marquer comme non lu » depuis le canal : la liste le garde non lu, et y retourner le lit, comme au bureau (#1535)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await expect(rangee(page, "général")).toHaveAccessibleName("général");
  const canal = await ouvrirCanal(page, "général");
  await canal.getByRole("button", { name: /^#général/ }).tap();
  await options(page).getByRole("button", { name: "Marquer comme non lu" }).tap();
  await expect(options(page)).toBeHidden();

  // Revenu à la liste, le canal est non lu : le quitter ne l'a pas lu.
  await canal.getByRole("button", { name: "Retour aux canaux" }).tap();
  await expect(canal).toBeHidden();
  await expect(rangee(page, "général")).toHaveAccessibleName("général, non lu");

  // Y retourner le lit, comme au bureau : en sortir puis y revenir.
  await rangee(page, "général").tap();
  await expect(canal).toBeVisible();
  await canal.getByRole("button", { name: "Retour aux canaux" }).tap();
  await expect(canal).toBeHidden();
  await expect(rangee(page, "général")).toHaveAccessibleName("général");
});

test("« Quitter le canal » : la fenêtre dit comment revenir ; « Annuler » ne quitte rien ; quitté, le canal sort de la liste et attend dans « Parcourir les canaux » (#985)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  const canal = await ouvrirCanal(page, "support-utilisateurs");
  const titre = canal.getByRole("button", { name: /^#support-utilisateurs/ });
  const confirmation = page.getByRole("alertdialog", { name: "Quitter #support-utilisateurs ?" });

  await titre.tap();
  await options(page).getByRole("button", { name: "Quitter le canal" }).tap();
  await expect(confirmation).toContainText("Vous ne recevrez plus ses messages.");
  await expect(confirmation).toContainText("Vous pourrez le rejoindre à nouveau depuis « Parcourir les canaux ».");
  await confirmation.getByRole("button", { name: "Annuler" }).tap();
  await expect(confirmation).toBeHidden();
  await expect(canal).toBeVisible();

  await titre.tap();
  await options(page).getByRole("button", { name: "Quitter le canal" }).tap();
  await confirmation.getByRole("button", { name: "Quitter le canal" }).tap();
  await expect(confirmation).toBeHidden();
  // Le téléphone revient à la liste, sans le canal.
  await expect(canal).toBeHidden();
  await expect(ecranCanaux(page).getByRole("heading", { level: 1 })).toContainText("Direction du numérique");
  await expect(rangee(page, "support-utilisateurs")).toHaveCount(0);
  await expect(rangee(page, "annonces")).toBeVisible();

  await ecranCanaux(page).getByRole("button", { name: "Parcourir les canaux" }).tap();
  const parcourir = page.getByRole("dialog", { name: "Parcourir les canaux" });
  const ligne = parcourir.locator(".browse-row").filter({ hasText: "support-utilisateurs" });
  await expect(ligne.getByRole("button", { name: "Rejoindre" })).toBeVisible();
  // Un canal encore rejoint s'y ouvre, il ne se rejoint pas.
  await expect(parcourir.locator(".browse-row").filter({ hasText: "annonces" }).getByRole("button", { name: "Ouvrir" })).toBeVisible();
});

test("seul administrateur : la fenêtre conseille de donner ce rôle avant de partir ; une conversation privée dit qu'une autre commencera (#985)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await (await optionsDepuisLaListe(page, "équipe-produit")).getByRole("button", { name: "Quitter le canal" }).tap();
  const canal = page.getByRole("alertdialog", { name: "Quitter #équipe-produit ?" });
  await expect(canal).toContainText("Ce canal est sur invitation : pour y revenir, il faudra qu’un de ses membres vous invite à nouveau.");
  await expect(canal).toContainText("Vous êtes son seul administrateur");
  await expect(canal).toContainText("donnez ce rôle à un autre membre, dans « Membres du canal »");
  // Un conseil, pas un refus : partir reste possible.
  await expect(canal.getByRole("button", { name: "Quitter le canal" })).toBeEnabled();
  await canal.getByRole("button", { name: "Annuler" }).tap();
  await expect(canal).toBeHidden();
  await expect(rangee(page, "équipe-produit")).toBeVisible();

  // Une conversation privée a ses propres mots, dans la feuille comme dans la fenêtre.
  const feuille = await optionsDepuisLaListe(page, "Karim Benali");
  await expect(feuille.getByRole("button", { name: "Fichiers partagés" })).toBeVisible();
  await expect(feuille.getByRole("button", { name: "Participants" })).toBeVisible();
  await expect(feuille.getByRole("button", { name: "Inviter des personnes" })).toHaveCount(0);
  await feuille.getByRole("button", { name: "Quitter la conversation" }).tap();
  const conversation = page.getByRole("alertdialog", { name: "Quitter la conversation avec Karim Benali ?" });
  await expect(conversation).toContainText("Karim Benali la garde.");
  await expect(conversation).toContainText("utilisez « Nouveau message » : une autre conversation commencera.");
  await conversation.getByRole("button", { name: "Quitter la conversation" }).tap();
  await expect(conversation).toBeHidden();
  await expect(rangee(page, "Karim Benali")).toHaveCount(0);
  await expect(rangee(page, "Nadia Haddad")).toBeVisible();
});

test("réunion Visio du canal : depuis la liste, « Lancer » pose son lien dans un canal pas même ouvert, et l'ouvre ; avec une salle, « Rejoindre » l'ouvre (#961)", async ({
  page,
  depart,
}) => {
  await noterLesOuvertures(page);
  await ouvrirDemo(page, depart);
  // Sans salle associée, depuis la liste (la démo a déjà lu les épinglés de « général ») : le lien
  // d'une nouvelle salle part dans le canal, et le navigateur l'ouvre.
  await (await optionsDepuisLaListe(page, "général")).getByRole("button", { name: "Lancer une réunion Visio" }).tap();
  await expect(options(page)).toBeHidden();
  await expect.poll(() => ouvertures(page)).toHaveLength(1);
  const salle = (await ouvertures(page))[0];
  const general = await ouvrirCanal(page, "général");
  await expect(general.locator(".msg[data-id]").filter({ hasText: salle })).toHaveCount(1);

  // Une salle associée : on la rejoint, et rien ne part dans le canal.
  await general.getByRole("button", { name: "Retour aux canaux" }).tap();
  const migration = await ouvrirCanal(page, "migration-tchap");
  await migration.getByRole("button", { name: /^#migration-tchap/ }).tap();
  await options(page).getByRole("button", { name: "Rejoindre la réunion Visio" }).tap();
  await expect(options(page)).toBeHidden();
  await expect.poll(() => ouvertures(page)).toEqual([salle, "https://visio.numerique.gouv.fr/mig-tcha-pdx"]);
  await expect(migration.locator(".msg[data-id]").filter({ hasText: "rejoignez la salle" })).toHaveCount(0);
});

test("appui long sur une conversation privée, « Masquer de la liste » : elle en sort, sans la quitter (#1825)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  const feuille = await optionsDepuisLaListe(page, "Karim Benali");
  await feuille.getByRole("button", { name: "Masquer de la liste" }).tap();
  await expect(feuille).toBeHidden();
  await expect(rangee(page, "Karim Benali")).toHaveCount(0);
  await expect(rangee(page, "Nadia Haddad")).toBeVisible();
});

const signets = (page: Page) => page.getByRole("dialog", { name: "Signets du canal" });

/** La démo, où l'on peut épingler partout ; ou non. */
const demo = (page: Page, depart: string, epingler: boolean) =>
  ouvrirDemo(page, epingler ? `${depart}${depart.includes("?") ? "&" : "?"}epingler` : depart);

test("« Signets du canal » : ses liens épinglés, le site où ils mènent ; un toucher ouvre le navigateur (#2044)", async ({
  page,
  depart,
}) => {
  await noterLesOuvertures(page);
  await demo(page, depart, false);
  const canal = await ouvrirCanal(page, "migration-tchap");
  await canal.getByRole("button", { name: /^#migration-tchap/ }).tap();
  // Le nombre se lit avant d'ouvrir la liste. La réunion Visio a sa ligne à elle.
  await options(page).getByRole("button", { name: /^Signets du canal\s*1$/ }).tap();
  await expect(signets(page)).toBeVisible();
  await expect(signets(page).getByText("Signets de #migration-tchap")).toBeFocused();
  await expect(signets(page).getByRole("listitem")).toHaveCount(1);
  await expect(signets(page).getByRole("listitem")).toContainText("docs.numerique.gouv.fr");
  await signets(page).getByRole("button", { name: /^Plan de migration/ }).tap();
  await expect(signets(page)).toBeHidden();
  expect(await ouvertures(page)).toEqual([expect.stringMatching(/^https:\/\/docs\.numerique\.gouv\.fr\//)]);
});

test("sans le droit d'épingler, les signets se lisent, sans rien à ajouter (#2044)", async ({ page, depart }) => {
  await demo(page, depart, false);
  const canal = await ouvrirCanal(page, "annonces");
  await canal.getByRole("button", { name: /^#annonces/ }).tap();
  await options(page).getByRole("button", { name: /^Signets du canal\s*Aucun$/ }).tap();
  await expect(signets(page)).toContainText("Aucun signet.");
  await expect(signets(page).getByRole("button", { name: "Ajouter un signet…" })).toHaveCount(0);
});

test("depuis la liste, « Signets du canal » ouvre le canal, puis ses signets (#2044)", async ({ page, depart }) => {
  await demo(page, depart, false);
  await (await optionsDepuisLaListe(page, "migration-tchap")).getByRole("button", { name: /^Signets du canal/ }).tap();
  await expect(signets(page).getByRole("button", { name: /^Plan de migration/ })).toBeVisible();
  await signets(page).getByRole("button", { name: "Fermer" }).tap();
  await expect(signets(page)).toBeHidden();
  await expect(page.getByRole("region", { name: "#migration-tchap", exact: true })).toBeVisible();
});

test("un signet s'ajoute et se retire ; le dernier retiré, le focus va au titre (#2044)", async ({ page, depart }) => {
  await demo(page, depart, true);
  const canal = await ouvrirCanal(page, "général");
  const ouvrir = async () => {
    await canal.getByRole("button", { name: /^#général/ }).tap();
    await options(page).getByRole("button", { name: /^Signets du canal/ }).tap();
  };
  await ouvrir();
  await expect(signets(page)).toContainText("Aucun signet.");
  for (const nom of ["Agenda", "Notes"]) {
    await signets(page).getByRole("button", { name: "Ajouter un signet…" }).tap();
    const fenetre = page.getByRole("dialog", { name: "Ajouter un signet" });
    await expect(fenetre).toContainText("dans les signets de");
    await fenetre.getByRole("textbox", { name: "Lien" }).fill(`https://exemple.fr/${nom}`);
    await fenetre.getByRole("textbox", { name: /^Titre/ }).fill(nom);
    await fenetre.getByRole("button", { name: "Ajouter le signet" }).tap();
    await expect(fenetre).toBeHidden();
    await ouvrir();
    await expect(signets(page).getByRole("button", { name: new RegExp(`^${nom}`) })).toBeVisible();
  }
  const retirer = (nom: string) => signets(page).getByRole("button", { name: `Retirer « ${nom} » des signets` });
  await retirer("Agenda").focus();
  await page.keyboard.press("Enter");
  await expect(signets(page).getByRole("listitem")).toHaveCount(1);
  await expect(retirer("Notes")).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(signets(page)).toContainText("Aucun signet.");
  await expect(signets(page).getByText("Signets de #général")).toBeFocused();
});

test("les adresses de la description s'ouvrent ; « Copier le lien du canal » le copie (#2044)", async ({ page, depart }) => {
  await noterLesOuvertures(page);
  await page.addInitScript(() => {
    const w = window as unknown as { __copies: string[] };
    w.__copies = [];
    if (navigator.clipboard) navigator.clipboard.writeText = async (texte: string) => void w.__copies.push(texte);
  });
  await ouvrirDemo(page, depart);
  const canal = await ouvrirCanal(page, "général");
  const feuille = () => canal.getByRole("button", { name: /^#général/ }).tap();
  await feuille();
  await options(page).getByRole("button", { name: "Paramètres du canal" }).tap();
  const fenetre = page.getByRole("dialog", { name: "Paramètres du canal" });
  await expect(fenetre.getByRole("textbox", { name: "Nom", exact: true })).not.toHaveValue("");
  await fenetre.getByRole("textbox", { name: /^Description/ }).fill("Informations\nAgenda : https://agenda.exemple.fr/direction.");
  await fenetre.getByRole("button", { name: "Enregistrer" }).tap();
  await expect(fenetre).toBeHidden();

  await feuille();
  await options(page).getByRole("link", { name: "https://agenda.exemple.fr/direction", exact: true }).tap();
  expect(await ouvertures(page)).toEqual(["https://agenda.exemple.fr/direction"]);
  await options(page).getByRole("button", { name: "Copier le lien du canal" }).tap();
  await expect(options(page)).toBeHidden();
  const copies = () => page.evaluate(() => (window as unknown as { __copies: string[] }).__copies);
  await expect.poll(copies).toEqual([expect.stringMatching(/^https:\/\/matrix\.to\/#\/[^$]+$/)]);
});
