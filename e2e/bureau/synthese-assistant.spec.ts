// Synthèse : l'assistant d'activation et la fenêtre de réglages (#1023). La démo les propose avec
// `?synthese-assistant` (fonction pas encore activée, moteur de synthèse pas téléchargé) et avec
// `?synthese` (fonction activée) ; ses refus ont chacun leur drapeau. Sans drapeau, rien n'apparaît.
// La clé du service ne se saisit jamais dans la page : la démo simule la fenêtre de confirmation
// du moteur (l'adresse attend, puis la décision arrive seule, 600 ms plus tard ; refusée une fois
// avec `?refus-synthese-cle`). Le vrai moteur, le vrai service et le vrai téléchargement ne
// passent pas ici.
import type { Locator, Page } from "@playwright/test";
import { expect, ouvrirDemo, sansNom, test } from "../outils";

/**
 * L'horloge de la page, installée avant qu'elle s'ouvre (#1743). Arrêtée sans l'être (`pauseAt`),
 * elle laissait tourner en temps réel les minuteries parties avant l'arrêt : un effacement d'annonce
 * effaçait « Synthèse activée. » pendant que l'essai croyait le temps figé. Vu sous WebKit sur Mac ;
 * sept secondes d'attente le montrent sous Chromium comme sous WebKit. Installée d'abord, l'horloge
 * les tient toutes.
 */
test.beforeEach(async ({ page }) => {
  await page.clock.install();
});

const avec = (depart: string, ...drapeaux: string[]) =>
  drapeaux.reduce((adresse, drapeau) => `${adresse}${adresse.includes("?") ? "&" : "?"}${drapeau}`, depart);
const ligne = (page: Page) => page.getByRole("navigation", { name: "Canaux" }).getByRole("button", { name: /^Synthèse/ });
const fenetre = (page: Page) => page.getByRole("dialog", { name: "Synthèse…" });
const etape = (page: Page, titre: string) => fenetre(page).getByRole("heading", { level: 2, name: titre });
const suivant = (page: Page) => fenetre(page).getByRole("button", { name: "Suivant" });
const titreReglages = (page: Page) => fenetre(page).getByRole("heading", { name: "Réglages de la Synthèse" });
/**
 * Un bouton activé au clavier, comme le fait un agent qui navigue sans souris. Un essai qui suit
 * le focus active ainsi chaque bouton dont il le suit : sous WebKit sur Mac, un clic ne donne pas
 * le focus au bouton, il le pose sur la fenêtre, et rien ne serait à rendre.
 */
async function auClavier(page: Page, bouton: Locator) {
  await bouton.focus();
  await page.keyboard.press("Enter");
}
/**
 * « Suivant », au clavier. Pendant le téléchargement du moteur de synthèse, la fenêtre change de
 * hauteur à chaque annonce d'avancée : un clic visé juste avant tomberait à côté du bouton.
 */
const avancer = (page: Page) => auClavier(page, suivant(page));
const erreur = (page: Page) => fenetre(page).getByRole("alert").filter({ hasText: /\S/ });
/** Ce que la page dit de la clé, dans une région `status`. */
const cleDit = (page: Page, texte: string | RegExp) => fenetre(page).getByRole("status").filter({ hasText: texte });
/** Annoncé aux lecteurs d'écran (région `status` de la page), ou affiché en message bref. */
const annonce = (page: Page, texte: string) => page.getByRole("status").filter({ hasText: texte });

const ADRESSE = "https://modeles.exemple.fr";
const ATTENTE = "Confirmez l’adresse et saisissez la clé dans la fenêtre qui s’est ouverte.";
const CONFIRMEE = "Une clé est confirmée pour cette adresse. Elle ne s’affiche pas.";
const SANS_CLE = /^Aucune clé n’est confirmée pour cette adresse\s: la Synthèse ne peut rien écrire\.$/;
/** Le temps de la fenêtre de confirmation simulée par la démo (`DEMO_KEY_WINDOW`), et un peu plus. */
const DECISION = 700;

async function menuDuCompte(page: Page) {
  await page.getByRole("button", { name: "Mon compte", exact: true }).click();
  return page.getByRole("menu", { name: "Mon compte" });
}

/** Ouvre la démo, puis la fenêtre « Synthèse… » par le menu du compte. */
async function ouvrir(page: Page, depart: string, ...drapeaux: string[]) {
  await ouvrirDemo(page, avec(depart, ...drapeaux));
  await rouvrir(page);
}

async function rouvrir(page: Page) {
  const menu = await menuDuCompte(page);
  await menu.getByRole("menuitem", { name: "Synthèse…", exact: true }).click();
  await expect(fenetre(page)).toBeVisible();
}

/**
 * De l'étape 1 à l'étape 2 : le consentement. Le moteur de synthèse (iterion) part alors seul.
 * `horloge` : l'horloge de la page s'arrête avant « Suivant », et l'avancée se lit à chaque pas.
 */
async function consentir(page: Page, { horloge = false } = {}) {
  await expect(etape(page, "Ce qui sort de l’appareil")).toBeVisible();
  await fenetre(page).getByRole("checkbox", { name: /^J’ai compris/ }).check();
  if (horloge) await page.clock.pauseAt(new Date(Date.now() + 2000));
  await avancer(page);
  await expect(etape(page, "Le service")).toBeFocused();
}

/** Remplit l'étape « Le service » : l'adresse. Ni la clé ni le modèle ne s'y saisissent. */
async function saisirLeService(page: Page) {
  await fenetre(page).getByLabel("Adresse du service").fill(ADRESSE);
}

/** Avance l'horloge arrêtée de la page, par petits pas. */
async function passer(page: Page, ms: number) {
  for (let reste = ms; reste > 0; reste -= 100) await page.clock.runFor(100);
}

/** La barre d'avancée du téléchargement du moteur de synthèse. */
const barre = (page: Page) => fenetre(page).getByRole("progressbar", { name: "Téléchargement du moteur de synthèse (iterion)" });
/** La ligne d'état du moteur de synthèse, pendant le téléchargement puis à sa fin : le même élément. */
const etatDuMoteur = (page: Page) => fenetre(page).getByText(/^(Téléchargement du moteur de synthèse \(iterion\)…|Le moteur de synthèse \(iterion\) est téléchargé)/);
const ECHEC =
  /^Le téléchargement du moteur de synthèse \(iterion\) a échoué\s: le téléchargement du moteur de synthèse a été interrompu\.$/;

/** Des étapes 1 à 6, au plus court ; le moteur de synthèse se télécharge seul en chemin. */
async function jusquAuRythme(page: Page) {
  await consentir(page);
  await saisirLeService(page);
  await avancer(page);
  await expect(etape(page, "Les canaux")).toBeFocused();
  await avancer(page);
  await expect(etape(page, "Ce qui compte pour vous")).toBeFocused();
  await avancer(page);
  await expect(etape(page, "La consigne")).toBeFocused();
  await avancer(page);
  await expect(etape(page, "Le rythme")).toBeFocused();
}

/** Aucun champ de la page ne reçoit une clé : ni dans la fenêtre, ni ailleurs. */
const champsSecrets = (page: Page) => page.locator('input[type="password"]');

test("sans drapeau, le menu du compte ne propose pas la Synthèse", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const menu = await menuDuCompte(page);
  await expect(menu.getByRole("menuitem", { name: "Apparence" })).toBeVisible();
  await expect(menu.getByRole("menuitem", { name: /Synthèse/ })).toHaveCount(0);
  await expect(ligne(page)).toHaveCount(0);
});

test("l'assistant, de la première étape à la ligne « Synthèse », la clé confirmée dans sa fenêtre", async ({ page, depart }) => {
  // Six étapes d'affilée, la confirmation, puis les réglages : le plus long parcours du fichier.
  test.slow();
  await ouvrir(page, depart, "synthese-assistant");
  await expect(ligne(page)).toHaveCount(0);

  // 1. Ce qui sort de l'appareil : rien ne continue sans l'accord.
  await expect(fenetre(page)).toContainText("Activer la Synthèse, étape 1 sur 6");
  await expect(fenetre(page)).toContainText("le nom affiché de leur auteur, le nom du canal et l’heure, avec votre consigne");
  await expect(fenetre(page)).toContainText("l’adresse IP de ce poste");
  await expect(fenetre(page)).toContainText("qu’il s’agit d’Alpaga (sa version) et, par le fichier demandé, le système de l’ordinateur");
  await expect(fenetre(page)).toContainText(
    "au téléchargement du moteur de synthèse (iterion). Ce téléchargement commence dès votre accord, en passant à l’étape suivante.",
  );
  // Le focus est sur le titre, décrit par l'étape : ce qui sort de l'appareil se lit avant la case qui l'accepte.
  await expect(etape(page, "Ce qui sort de l’appareil")).toBeFocused();
  await expect(etape(page, "Ce qui sort de l’appareil")).toHaveAccessibleDescription("Activer la Synthèse, étape 1 sur 6");
  await page.keyboard.press("Tab");
  await expect(fenetre(page).getByRole("checkbox", { name: /^J’ai compris/ })).toBeFocused();
  await expect(fenetre(page)).toContainText("effacés à la déconnexion");
  await expect(suivant(page)).toBeDisabled();
  await expect(suivant(page)).toHaveAccessibleDescription("Cochez la case pour continuer.");
  expect(await sansNom(fenetre(page))).toEqual([]);
  await consentir(page);

  // 2. Le service : son adresse. Ni la clé ni le modèle ne se saisissent ici, et la page le dit.
  await expect(fenetre(page)).toContainText("étape 2 sur 6");
  await expect(suivant(page)).toBeDisabled();
  await expect(champsSecrets(page)).toHaveCount(0);
  await expect(cleDit(page, /^La clé du service ne se saisit pas ici\s: après «\sActiver\s», une fenêtre à part s’ouvre/)).toBeVisible();
  // Sans clé, le service ne peut pas être interrogé : pas de « Vérifier » dans l'assistant.
  await expect(fenetre(page).getByRole("button", { name: "Vérifier" })).toHaveCount(0);
  await fenetre(page).getByLabel("Adresse du service").fill(ADRESSE);
  await expect(fenetre(page).getByText(/^Choisi à la confirmation de la clé\s: le modèle DeepSeek le plus récent du service\./)).toBeVisible();
  await expect(fenetre(page).getByRole("textbox")).toHaveCount(1);
  await expect(suivant(page)).toBeEnabled();
  expect(await sansNom(fenetre(page))).toEqual([]);

  // Le moteur de synthèse (iterion) se télécharge seul, sans bouton, et l'assistant n'attend pas sa fin.
  await expect(fenetre(page).getByRole("button", { name: /^Télécharger/ })).toHaveCount(0);
  await expect(etatDuMoteur(page)).toBeVisible();
  await avancer(page);

  // 3. Les canaux : ceux que le moteur dit lisibles, ceux d'équipe et les forums cochés. Ni
  // message direct, ni salon ouvert aux externes : la page dit pourquoi ils manquent.
  await expect(etape(page, "Les canaux")).toBeFocused();
  await expect(fenetre(page).getByRole("radio", { name: /^Les canaux que je coche/ })).toBeChecked();
  await expect(fenetre(page).getByRole("checkbox", { name: "#général" })).toBeChecked();
  await expect(fenetre(page).getByRole("group", { name: "Direction du numérique" })).toBeVisible();
  await expect(fenetre(page).getByRole("group", { name: "Conversations privées" })).toHaveCount(0);
  await expect(fenetre(page).getByRole("checkbox", { name: "Marie Lefèvre" })).toHaveCount(0);
  await expect(fenetre(page).getByRole("checkbox", { name: "#prestataires" })).toHaveCount(0);
  await expect(fenetre(page)).toContainText(/Non proposés, la synthèse ne les lit pas\s: 4 messages directs, 2 salons ouverts aux externes\./);
  await fenetre(page).getByRole("button", { name: "Tout décocher" }).click();
  await expect(fenetre(page).getByRole("checkbox", { checked: true })).toHaveCount(0);
  await expect(suivant(page)).toBeDisabled();
  await expect(suivant(page)).toHaveAccessibleDescription("Cochez au moins un canal.");
  await fenetre(page).getByRole("button", { name: "Tout cocher" }).click();
  await expect(fenetre(page).getByRole("checkbox", { checked: false })).toHaveCount(0);
  const tous = fenetre(page).getByRole("radio", { name: /^Tous les canaux que la synthèse peut lire/ });
  await tous.check();
  await expect(tous).toHaveAccessibleName(/\d+ canaux aujourd’hui\. Un canal rejoint plus tard n’est lu qu’une fois ajouté ici\./);
  await fenetre(page).getByRole("radio", { name: /^Les canaux que je coche/ }).check();
  // Les canaux cochés reviennent tels qu'ils étaient.
  await expect(fenetre(page).getByRole("checkbox", { checked: false })).toHaveCount(0);
  await expect(fenetre(page)).toContainText("Un canal que vous quittez sort des réglages.");
  expect(await sansNom(fenetre(page))).toEqual([]);
  await avancer(page);

  // 4. Les questions.
  await expect(etape(page, "Ce qui compte pour vous")).toBeFocused();
  await fenetre(page).getByLabel("Mon rôle et mes sujets").fill("Cheffe de projet de la migration");
  await fenetre(page).getByRole("checkbox", { name: "Les décisions" }).check();
  await fenetre(page).getByRole("checkbox", { name: "Les échéances" }).check();
  await fenetre(page).getByLabel("Autre chose qui compte", { exact: true }).fill("les messages de la direction");
  await fenetre(page).getByRole("checkbox", { name: "Le bavardage" }).check();
  await fenetre(page).getByRole("radio", { name: "Détaillée" }).check();
  await fenetre(page).getByRole("radio", { name: "Par canal" }).check();
  expect(await sansNom(fenetre(page))).toEqual([]);
  await avancer(page);

  // 5. La consigne : assemblée des réponses, modifiable, reconstruite à la demande.
  await expect(etape(page, "La consigne")).toBeFocused();
  const consigne = fenetre(page).getByLabel("Consigne");
  const assemblee = await consigne.inputValue();
  expect(assemblee).toContain("## Qui je suis\nCheffe de projet de la migration");
  expect(assemblee).toContain("- les décisions prises ou à prendre\n- les échéances et les dates à tenir\n- les messages de la direction");
  expect(assemblee).toContain("## Ce qui ne compte pas\n- le bavardage");
  expect(assemblee).toContain("détaillée");
  expect(assemblee).toContain("par canal");
  await expect(fenetre(page)).toContainText(`${assemblee.length} sur 8000 caractères`);
  await consigne.fill("Ma consigne à moi.");
  await expect(fenetre(page)).toContainText("18 sur 8000 caractères");
  await expect(fenetre(page)).toContainText("Modifiée à la main, la consigne ne suit plus vos réponses");
  // Écrite à la main, elle n'est remplacée qu'après une question : « Garder la mienne », ou Échap, la laissent.
  const reconstruire = fenetre(page).getByRole("button", { name: "Reconstruire depuis mes réponses" });
  await auClavier(page, reconstruire);
  await expect(fenetre(page).getByText("La consigne modifiée à la main sera remplacée par celle de vos réponses.")).toBeVisible();
  await expect(fenetre(page).getByLabel("Consigne")).toHaveCount(1);
  await auClavier(page, fenetre(page).getByRole("button", { name: "Garder la mienne" }));
  await expect(consigne).toHaveValue("Ma consigne à moi.");
  await expect(reconstruire).toBeFocused();
  await reconstruire.click();
  await page.keyboard.press("Escape");
  await expect(fenetre(page).getByRole("button", { name: "Remplacer" })).toHaveCount(0);
  await expect(fenetre(page)).toBeVisible();
  await expect(consigne).toHaveValue("Ma consigne à moi.");
  await reconstruire.click();
  await fenetre(page).getByRole("button", { name: "Remplacer" }).click();
  await expect(consigne).toHaveValue(assemblee);
  await expect(fenetre(page).getByText("Modifiée à la main")).toHaveCount(0);

  // « Essayer » attend la clé, qui ne viendra qu'après « Activer » : il le dit.
  const essayer = fenetre(page).getByRole("button", { name: "Essayer" });
  await expect(essayer).toBeDisabled();
  await expect(essayer).toHaveAccessibleDescription(
    /^La clé du service se saisit après «\sActiver\s», dans la fenêtre de confirmation qui s’ouvre alors\.$/,
  );
  expect(await sansNom(fenetre(page))).toEqual([]);
  await avancer(page);

  // 6. Le rythme, puis « Activer ».
  await expect(etape(page, "Le rythme")).toBeFocused();
  await expect(fenetre(page).getByRole("radio", { name: /^À la demande/ })).toBeChecked();
  await fenetre(page).getByRole("radio", { name: "Une fois par jour" }).check();
  await expect(fenetre(page).getByLabel("Heure de la synthèse")).toHaveValue("08:00");
  await fenetre(page).getByLabel("Heure de la synthèse").fill("07:30");
  expect(await sansNom(fenetre(page))).toEqual([]);
  // L'horloge arrêtée : l'enregistrement, puis la décision de la fenêtre, se lisent pas à pas.
  await page.clock.pauseAt(new Date(Date.now() + 2000));
  await fenetre(page).getByRole("button", { name: "Activer" }).click();
  await passer(page, 400);

  // Enregistrée, la Synthèse attend la clé : les réglages prennent la place de l'assistant, et le
  // disent. Rien n'annonce encore « Synthèse activée. ».
  await expect(titreReglages(page)).toBeVisible();
  await expect(cleDit(page, ATTENTE)).toBeVisible();
  await expect(fenetre(page).getByRole("button", { name: "Rouvrir la fenêtre de confirmation" })).toBeVisible();
  await expect(annonce(page, "Synthèse activée.")).toHaveCount(0);
  await expect(page.getByRole("main", { name: "Synthèse" })).toHaveCount(0);
  await expect(champsSecrets(page)).toHaveCount(0);

  // La fenêtre de confirmation décide : la clé est confirmée, la Synthèse est activée.
  await passer(page, DECISION);
  await expect(fenetre(page)).toBeHidden();
  await expect(page.getByRole("main", { name: "Synthèse" })).toBeVisible();
  await expect(ligne(page)).toBeVisible();
  await expect(annonce(page, "Synthèse activée.")).toBeAttached();
  await page.clock.resume();

  // L'entrée du menu ouvre maintenant les réglages, avec ce qui vient d'être saisi, et la clé confirmée.
  await rouvrir(page);
  await expect(titreReglages(page)).toBeVisible();
  await expect(fenetre(page).getByLabel("Adresse du service")).toHaveValue(ADRESSE);
  await expect(cleDit(page, CONFIRMEE)).toBeVisible();
  await expect(fenetre(page).getByRole("button", { name: "Changer la clé…" })).toBeVisible();
  // Le modèle, choisi à la confirmation de la clé : le DeepSeek le plus récent du service.
  await expect(fenetre(page).getByRole("textbox", { name: "Modèle" })).toHaveValue("deepseek-v4-pro");
  await expect(fenetre(page).getByLabel("Consigne")).toHaveValue(assemblee);
  await expect(fenetre(page).getByLabel("Heure de la synthèse")).toHaveValue("07:30");
});

test("la fenêtre de confirmation refusée : la clé manque, « Saisir la clé… » la redemande, et l'activation est dite à la confirmation", async ({ page, depart }) => {
  await ouvrir(page, depart, "synthese-assistant", "refus-synthese-cle");
  await jusquAuRythme(page);
  await page.clock.pauseAt(new Date(Date.now() + 2000));
  await fenetre(page).getByRole("button", { name: "Activer" }).click();
  await passer(page, 400);
  await expect(cleDit(page, ATTENTE)).toBeVisible();
  // La fenêtre refuse : l'adresse n'attend plus, et aucune clé ne la sert.
  await passer(page, DECISION);
  await expect(titreReglages(page)).toBeVisible();
  await expect(cleDit(page, SANS_CLE)).toBeVisible();
  await expect(annonce(page, "Synthèse activée.")).toHaveCount(0);
  // « Vérifier » et « Essayer » attendent la clé, et le disent.
  await expect(fenetre(page).getByRole("button", { name: "Vérifier" })).toBeDisabled();
  await expect(fenetre(page).getByRole("button", { name: "Essayer" })).toHaveAccessibleDescription(
    /^Aucune clé n’est confirmée pour cette adresse\s: «\sSaisir la clé…\s» ouvre la fenêtre où la saisir\.$/,
  );
  const saisir = fenetre(page).getByRole("button", { name: "Saisir la clé…" });
  await saisir.click();
  await passer(page, 200);
  await expect(cleDit(page, ATTENTE)).toBeVisible();
  await passer(page, DECISION);
  // Confirmée cette fois : la Synthèse est activée, et sa vue s'ouvre.
  await expect(fenetre(page)).toBeHidden();
  await expect(page.getByRole("main", { name: "Synthèse" })).toBeVisible();
  await expect(annonce(page, "Synthèse activée.")).toBeAttached();
});

test("un service sans DeepSeek : rien n'est choisi au hasard, et la Synthèse attend un modèle", async ({ page, depart }) => {
  await ouvrir(page, depart, "synthese-assistant", "synthese-sans-deepseek");
  await jusquAuRythme(page);
  await fenetre(page).getByRole("button", { name: "Activer" }).click();
  // La clé confirmée, les réglages s'ouvrent : la liste est là, et c'est à la personne de choisir.
  await expect(titreReglages(page)).toBeVisible();
  const modele = fenetre(page).getByRole("combobox", { name: "Modèle" });
  await expect(modele).toHaveValue("");
  await expect(modele).toHaveAccessibleDescription(/^Aucun modèle n’est choisi\. \d+ modèles proposés par le service\./);
  await expect(fenetre(page).getByText(/^Aucun modèle n’est choisi\. /)).toBeInViewport();
  await expect(annonce(page, "Synthèse activée.")).toHaveCount(0);
  await expect(fenetre(page).getByRole("button", { name: "Enregistrer" })).toBeDisabled();
  await expect(fenetre(page).getByRole("button", { name: "Essayer" })).toBeDisabled();
  await page.keyboard.press("Escape");
  await expect(fenetre(page)).toBeHidden();

  // La vue le dit aussi, et son bouton y ramène.
  await ligne(page).click();
  await page.getByRole("main", { name: "Synthèse" }).getByRole("button", { name: "Choisir un modèle…" }).click();
  await expect(titreReglages(page)).toBeVisible();
  await modele.click();
  await fenetre(page).getByRole("option", { name: "modele-rapide" }).click();
  await fenetre(page).getByRole("button", { name: "Enregistrer" }).click();
  await expect(fenetre(page)).toBeHidden();
  await expect(page.getByRole("main", { name: "Synthèse" }).getByRole("button", { name: "Choisir un modèle…" })).toHaveCount(0);
});

test("« Essayer » dit pourquoi il attend, tant que le moteur de synthèse n'est pas téléchargé", async ({ page, depart }) => {
  await ouvrir(page, depart, "synthese-assistant");
  // L'horloge arrêtée : le téléchargement, parti seul, ne finit pas pendant l'essai.
  await consentir(page, { horloge: true });
  await saisirLeService(page);
  await avancer(page);
  await avancer(page);
  await avancer(page);
  await expect(etape(page, "La consigne")).toBeFocused();
  const essayer = fenetre(page).getByRole("button", { name: "Essayer" });
  await expect(essayer).toBeDisabled();
  await expect(essayer).toHaveAccessibleDescription(/attend le moteur de synthèse \(iterion\), qui n’est pas encore téléchargé/);
  // « Activer » l'attend aussi, et le dit.
  await avancer(page);
  const activer = fenetre(page).getByRole("button", { name: "Activer" });
  await expect(activer).toBeDisabled();
  await expect(activer).toHaveAccessibleDescription(/Le moteur de synthèse \(iterion\) n’est pas encore téléchargé/);
});

test("une adresse sans https : « Suivant » le dit dès la saisie", async ({ page, depart }) => {
  await ouvrir(page, depart, "synthese-assistant");
  await consentir(page);
  await fenetre(page).getByLabel("Adresse du service").fill("http://modeles.exemple.fr");
  await expect(suivant(page)).toBeDisabled();
  await expect(suivant(page)).toHaveAccessibleDescription("L’adresse du service doit commencer par https://.");
  await fenetre(page).getByLabel("Adresse du service").fill(ADRESSE);
  await expect(suivant(page)).toBeEnabled();
});

test("rien ne part vers GitHub avant l'accord : le téléchargement part au passage à l'étape 2, pas à la case cochée", async ({ page, depart }) => {
  await ouvrir(page, depart, "synthese-assistant");
  // L'horloge arrêtée avant la case : un téléchargement parti à la case cochée suivrait cette horloge.
  await page.clock.pauseAt(new Date(Date.now() + 2000));
  await fenetre(page).getByRole("checkbox", { name: /^J’ai compris/ }).check();
  // Parti à la case cochée, le téléchargement simulé (1,5 s) serait fini avant « Suivant ».
  await passer(page, 2000);
  await avancer(page);
  await expect(etape(page, "Le service")).toBeFocused();
  await expect(fenetre(page).getByText("Téléchargement du moteur de synthèse (iterion)…")).toBeVisible();
  await expect(barre(page)).not.toHaveAttribute("value");
  await passer(page, 300);
  await expect(barre(page)).toHaveAttribute("value", "25");
});

test("le téléchargement du moteur de synthèse échoue, puis réussit", async ({ page, depart }) => {
  await ouvrir(page, depart, "synthese-assistant", "refus-synthese-moteur");
  await consentir(page, { horloge: true });
  // Parti seul : aucun bouton à presser, une barre et son libellé.
  await expect(barre(page)).toBeVisible();
  await expect(fenetre(page).getByText("Téléchargement du moteur de synthèse (iterion)…")).toBeVisible();
  await expect(fenetre(page).getByRole("button", { name: /^Télécharger/ })).toHaveCount(0);
  await passer(page, 600);
  await expect(barre(page)).toHaveAttribute("value", "50");
  await expect(fenetre(page).getByText(/^50\s%$/)).toBeVisible();
  await passer(page, 400);
  await expect(erreur(page)).toHaveText(ECHEC);
  await expect(barre(page)).toHaveCount(0);
  // Un échec ne relance rien de lui-même : le temps passe, l'erreur reste, « Réessayer » attend.
  await passer(page, 2000);
  await expect(erreur(page)).toHaveText(ECHEC);
  const reessayer = fenetre(page).getByRole("button", { name: "Réessayer" });
  await expect(reessayer).toHaveAccessibleDescription(ECHEC);
  await auClavier(page, reessayer);
  await expect(erreur(page)).toHaveCount(0);
  await expect(reessayer).toHaveCount(0);
  // « Réessayer » disparu, son focus passe à la ligne d'état, qui le garde jusqu'à la fin.
  await expect(etatDuMoteur(page)).toBeFocused();
  await passer(page, 1500);
  await expect(fenetre(page)).toContainText("Le moteur de synthèse (iterion) est téléchargé (version 0.0.0-demo).");
  await expect(fenetre(page).getByText("Le moteur de synthèse (iterion) est téléchargé")).toBeFocused();
  await expect(annonce(page, "Moteur de synthèse (iterion) téléchargé.")).toBeAttached();
});

test("un système sans moteur de synthèse : l'assistant le dit et ne va pas plus loin", async ({ page, depart }) => {
  await ouvrir(page, depart, "synthese-sans-moteur");
  await consentir(page);
  // Dit à sa place, avec le moteur de synthèse, et pas seulement près de « Suivant ».
  await expect(fenetre(page).locator(".note")).toHaveText(/^Ce système n’a pas de moteur de synthèse \(iterion\)\s: la Synthèse ne peut pas y être activée\.$/);
  await expect(fenetre(page).getByRole("button", { name: /^Télécharger/ })).toHaveCount(0);
  await saisirLeService(page);
  await expect(suivant(page)).toBeDisabled();
  await expect(suivant(page)).toHaveAccessibleDescription(/Ce système n’a pas de moteur de synthèse/);
});

test("le moteur refuse d'activer : son message s'affiche et l'assistant reste ouvert", async ({ page, depart }) => {
  await ouvrir(page, depart, "synthese-assistant", "refus-synthese-reglages");
  await jusquAuRythme(page);
  const activer = fenetre(page).getByRole("button", { name: "Activer" });
  await expect(activer).toBeEnabled();
  await activer.click();
  await expect(erreur(page)).toHaveText(
    /^Le moteur a refusé d’activer la Synthèse\s: le service de synthèse a refusé ces réglages\.$/,
  );
  await expect(etape(page, "Le rythme")).toBeVisible();
  await expect(activer).toBeEnabled();
  await expect(ligne(page)).toHaveCount(0);
});

test("fermer l'assistant ne perd rien : pas de question, et la réouverture retrouve la saisie", async ({ page, depart }) => {
  await ouvrir(page, depart, "synthese-assistant");
  await consentir(page);
  await saisirLeService(page);
  await avancer(page);
  await expect(etape(page, "Les canaux")).toBeFocused();
  await fenetre(page).getByRole("checkbox", { name: "#général" }).uncheck();

  // Les réponses restent dans la session : Échap ferme aussitôt, sans question ni message.
  await page.keyboard.press("Escape");
  await expect(fenetre(page)).toBeHidden();
  await expect(page.locator(".toast")).toHaveCount(0);

  // Réouverture : la même étape, la même saisie.
  await rouvrir(page);
  await expect(etape(page, "Les canaux")).toBeFocused();
  await expect(fenetre(page).getByRole("checkbox", { name: "#général" })).not.toBeChecked();
  await fenetre(page).getByRole("button", { name: "Précédent" }).click();
  await expect(etape(page, "Le service")).toBeFocused();
  await expect(fenetre(page).getByLabel("Adresse du service")).toHaveValue(ADRESSE);
  // Un clic sur le fond ferme de même.
  await page.locator(".overlay").click({ position: { x: 5, y: 5 } });
  await expect(fenetre(page)).toBeHidden();
});

test("les raccourcis globaux remplacent l'assistant, qui n'a rien à perdre", async ({ page, depart }) => {
  await ouvrir(page, depart, "synthese-assistant");
  await consentir(page);
  await saisirLeService(page);
  await page.keyboard.press("ControlOrMeta+k");
  await expect(fenetre(page)).toBeHidden();
  await expect(page.getByRole("dialog", { name: "Aller à ou rechercher" })).toBeVisible();
  await expect(page.locator(".toast")).toHaveCount(0);
});

test.describe("réglages, la Synthèse activée", () => {
  const reglages = (page: Page) => page.getByRole("main", { name: "Synthèse" }).getByRole("button", { name: "Réglages" });

  /** Ouvre la vue « Synthèse », puis ses réglages par le bouton de son en-tête. */
  async function ouvrirLesReglages(page: Page, depart: string, ...drapeaux: string[]) {
    await ouvrirDemo(page, avec(depart, "synthese", ...drapeaux));
    await ligne(page).click();
    await reglages(page).click();
    await expect(titreReglages(page)).toBeVisible();
  }

  test("les réglages s'ouvrent depuis la vue, s'enregistrent et se retrouvent", async ({ page, depart }) => {
    await ouvrirLesReglages(page, depart);
    await expect(fenetre(page).getByLabel("Adresse du service")).toHaveValue("https://modeles.exemple.fr/v1");
    await expect(fenetre(page).getByRole("textbox", { name: "Modèle" })).toHaveValue("modele-de-demonstration");
    await expect(fenetre(page).getByRole("checkbox", { name: "#annonces" })).toBeChecked();
    await expect(fenetre(page).getByRole("checkbox", { name: "#support-utilisateurs" })).not.toBeChecked();
    await expect(fenetre(page).getByLabel("Consigne")).toHaveValue(/^Signale ce qui me demande une action/);
    await expect(fenetre(page).getByRole("radio", { name: "Toutes les 2 heures" })).toBeChecked();
    // Aucune option de bannière, et aucun champ de clé : la clé confirmée ne revient jamais dans la page.
    await expect(fenetre(page).getByText(/bannière/i)).toHaveCount(0);
    await expect(champsSecrets(page)).toHaveCount(0);
    await expect(cleDit(page, CONFIRMEE)).toBeVisible();
    expect(await sansNom(fenetre(page))).toEqual([]);

    await fenetre(page).getByRole("radio", { name: "Toutes les 4 heures" }).check();
    await fenetre(page).getByRole("checkbox", { name: "#support-utilisateurs" }).check();
    await fenetre(page).getByRole("button", { name: "Enregistrer" }).click();
    await expect(fenetre(page)).toBeHidden();
    await expect(page.locator(".toast")).toHaveText("Réglages de la Synthèse enregistrés.");

    await reglages(page).click();
    await expect(fenetre(page).getByRole("radio", { name: "Toutes les 4 heures" })).toBeChecked();
    await expect(fenetre(page).getByRole("checkbox", { name: "#support-utilisateurs" })).toBeChecked();
  });

  /** Les modèles de la liste ouverte, tels qu'ils se lisent. */
  const modeles = (page: Page) => fenetre(page).getByRole("listbox", { name: "Modèles du service" }).getByRole("option");

  test("petite fenêtre, champ en bas : la liste qui s'ouvre vient à l'écran", async ({ page, depart }) => {
    await page.setViewportSize({ width: 640, height: 360 });
    await ouvrirLesReglages(page, depart);
    await fenetre(page).getByRole("button", { name: "Vérifier" }).click();
    const modele = fenetre(page).getByRole("combobox", { name: "Modèle" });
    await expect(modele).toBeVisible();
    await modele.focus();
    await modele.evaluate((champ) => champ.scrollIntoView({ block: "end" }));
    await page.keyboard.press("ControlOrMeta+a");
    await page.keyboard.type("deep");
    await expect(modeles(page).first()).toBeVisible();
    await expect(fenetre(page).getByRole("listbox", { name: "Modèles du service" })).toBeInViewport({ ratio: 0.95 });
    await expect(modele).toBeInViewport();
  });

  test("« Vérifier » donne les modèles du service, où chercher au clavier", async ({ page, depart }) => {
    await ouvrirLesReglages(page, depart);
    await fenetre(page).getByRole("button", { name: "Vérifier" }).click();
    const modele = fenetre(page).getByRole("combobox", { name: "Modèle" });
    await expect(modele).toHaveAccessibleDescription(/^6 modèles proposés par le service\./);
    // Le modèle déjà choisi n'est jamais remplacé, et la liste attend un geste.
    await expect(modele).toHaveValue("modele-de-demonstration");
    await expect(modeles(page)).toHaveCount(0);

    // Taper réduit la liste ; les flèches désignent, Entrée choisit, le focus ne quitte pas le champ.
    await modele.focus();
    await page.keyboard.press("ControlOrMeta+a");
    await page.keyboard.type("DEEP v4");
    await expect(modeles(page)).toHaveText(["deepseek-v4-pro"]);
    await expect(fenetre(page).getByRole("status").filter({ hasText: /^1 modèle trouvé$/ })).toBeAttached();
    await page.keyboard.press("ArrowDown");
    await expect(modeles(page).first()).toHaveAttribute("aria-selected", "true");
    await page.keyboard.press("Enter");
    await expect(modele).toHaveValue("deepseek-v4-pro");
    await expect(modele).toBeFocused();
    await expect(modeles(page)).toHaveCount(0);

    // Échap ferme la liste, et elle seule : les réglages restent, sans question.
    await page.keyboard.press("ArrowDown");
    await expect(modeles(page)).toHaveCount(6);
    expect(await sansNom(fenetre(page))).toEqual([]);
    await page.keyboard.press("Escape");
    await expect(modeles(page)).toHaveCount(0);
    await expect(titreReglages(page)).toBeVisible();
    await expect(fenetre(page).getByText(/changements non enregistrés/)).toHaveCount(0);

    await fenetre(page).getByRole("button", { name: "Enregistrer" }).click();
    await expect(fenetre(page)).toBeHidden();
    await reglages(page).click();
    await expect(fenetre(page).getByRole("textbox", { name: "Modèle" })).toHaveValue("deepseek-v4-pro");
  });

  test("la liste des modèles, à la souris : par-dessus la suite, sans rien déplacer ; un modèle inadapté est signalé", async ({ page, depart }) => {
    await ouvrirLesReglages(page, depart);
    await fenetre(page).getByRole("button", { name: "Vérifier" }).click();
    const modele = fenetre(page).getByRole("combobox", { name: "Modèle" });
    await expect(modele).toBeVisible();
    const suite = fenetre(page).getByRole("group", { name: "Canaux", exact: true }).or(fenetre(page).getByText("Tapez pour chercher"));
    const avant = await suite.first().boundingBox();
    await fenetre(page).getByRole("button", { name: "Modèles du service" }).click();
    await expect(modele).toBeFocused();
    await expect(modeles(page)).toHaveCount(6);
    expect(await suite.first().boundingBox()).toEqual(avant);
    const ancien = modeles(page).filter({ hasText: "modele-ancien" });
    await expect(ancien).toContainText("ne convient pas, d’après le service");
    // Chaque nom se lit en entier dans la fenêtre, le dernier compris.
    await modeles(page).last().scrollIntoViewIfNeeded();
    await expect(modeles(page).last()).toBeInViewport({ ratio: 1 });
    await ancien.click();
    await expect(modele).toHaveValue("modele-ancien");
    await expect(modeles(page)).toHaveCount(0);
    await expect(modele).toHaveAccessibleDescription(/D’après le service, ce modèle ne convient pas à la Synthèse/);
  });

  test("un nom hors de la liste reste saisissable, et s'enregistre tel quel", async ({ page, depart }) => {
    await ouvrirLesReglages(page, depart);
    await fenetre(page).getByRole("button", { name: "Vérifier" }).click();
    const modele = fenetre(page).getByRole("combobox", { name: "Modèle" });
    await modele.fill("modele-hors-liste");
    await expect(fenetre(page).getByText("Aucun modèle du service ne porte ce nom.")).toBeVisible();
    await page.keyboard.press("Enter");
    await expect(modele).toHaveValue("modele-hors-liste");
    await fenetre(page).getByRole("button", { name: "Enregistrer" }).click();
    await expect(fenetre(page)).toBeHidden();
    await reglages(page).click();
    await expect(fenetre(page).getByRole("textbox", { name: "Modèle" })).toHaveValue("modele-hors-liste");
  });

  test("le service refuse la vérification : l'erreur est dite, le modèle se saisit à la main", async ({ page, depart }) => {
    await ouvrirLesReglages(page, depart, "refus-synthese-service");
    await fenetre(page).getByRole("button", { name: "Vérifier" }).click();
    await expect(erreur(page)).toHaveText(/^La vérification du service a échoué\s: le service a refusé la clé \(401\)\.$/);
    // L'erreur est reliée à l'adresse qu'elle concerne.
    await expect(fenetre(page).getByLabel("Adresse du service")).toHaveAccessibleDescription(/le service a refusé la clé/);
    await expect(fenetre(page).getByRole("combobox", { name: "Modèle" })).toHaveCount(0);
    await fenetre(page).getByRole("textbox", { name: "Modèle" }).fill("modele-saisi");
    await expect(fenetre(page).getByRole("button", { name: "Enregistrer" })).toBeEnabled();
  });

  test("« Changer la clé… » ouvre la fenêtre de confirmation, et la page suit sa décision", async ({ page, depart }) => {
    await ouvrirLesReglages(page, depart);
    await page.clock.pauseAt(new Date(Date.now() + 2000));
    await fenetre(page).getByRole("button", { name: "Changer la clé…" }).click();
    await passer(page, 200);
    await expect(cleDit(page, ATTENTE)).toBeVisible();
    await expect(fenetre(page).getByRole("button", { name: "Rouvrir la fenêtre de confirmation" })).toBeVisible();
    // Pendant l'attente, le service ne s'interroge pas : la clé n'est pas encore confirmée.
    await expect(fenetre(page).getByRole("button", { name: "Vérifier" })).toBeDisabled();
    await expect(champsSecrets(page)).toHaveCount(0);
    await passer(page, DECISION);
    await expect(cleDit(page, CONFIRMEE)).toBeVisible();
    await expect(fenetre(page).getByRole("button", { name: "Vérifier" })).toBeEnabled();
    // Rien n'a été saisi dans la page : Échap ferme sans question.
    await page.keyboard.press("Escape");
    await expect(fenetre(page)).toBeHidden();
  });

  test("une autre adresse : la page dit qu'une fenêtre s'ouvrira à l'enregistrement, et rien ne part avec l'ancienne clé", async ({ page, depart }) => {
    await ouvrirLesReglages(page, depart);
    const enregistrer = fenetre(page).getByRole("button", { name: "Enregistrer" });
    await fenetre(page).getByLabel("Adresse du service").fill("https://modeles.exemple.fr/v2");
    await expect(cleDit(page, /^Une autre adresse\s: à l’enregistrement, une fenêtre à part s’ouvrira pour la confirmer et recevoir sa clé\./)).toBeVisible();
    await expect(fenetre(page).getByRole("button", { name: "Vérifier" })).toBeDisabled();
    await expect(fenetre(page).getByRole("button", { name: "Essayer" })).toBeDisabled();
    await expect(fenetre(page).getByRole("button", { name: "Essayer" })).toHaveAccessibleDescription(
      /^Cette adresse n’est pas encore enregistrée\s: «\sEnregistrer\s» ouvre la fenêtre où la confirmer et saisir sa clé\.$/,
    );
    // La même adresse écrite autrement n'en est pas une autre.
    await fenetre(page).getByLabel("Adresse du service").fill("https://Modeles.Exemple.FR:443/v1/");
    await expect(cleDit(page, CONFIRMEE)).toBeVisible();
    await fenetre(page).getByLabel("Adresse du service").fill("https://modeles.exemple.fr/v2");
    await expect(enregistrer).toBeEnabled();
    await page.clock.pauseAt(new Date(Date.now() + 2000));
    await enregistrer.click();
    await passer(page, 400);
    await expect(fenetre(page)).toBeHidden();
    await expect(page.locator(".toast")).toHaveText(`Réglages de la Synthèse enregistrés. ${ATTENTE}`);
    await passer(page, DECISION);
    await page.clock.resume();
    await reglages(page).click();
    await expect(fenetre(page).getByLabel("Adresse du service")).toHaveValue("https://modeles.exemple.fr/v2");
    await expect(cleDit(page, CONFIRMEE)).toBeVisible();
  });

  test("« Essayer » montre une synthèse d'essai avec la clé confirmée", async ({ page, depart }) => {
    await ouvrirLesReglages(page, depart);
    await fenetre(page).getByRole("button", { name: "Essayer" }).click();
    const essai = fenetre(page).getByRole("article", { name: "Revue de code et retour d’expérience" });
    await expect(essai).toBeVisible();
    await expect(fenetre(page)).toContainText("Synthèse d’essai, non enregistrée");
    await expect(essai.getByRole("listitem")).toHaveCount(2);
    await expect(essai.getByRole("button")).toHaveCount(0);
    await expect(essai.getByRole("link")).toHaveCount(0);
    // Rien n'est enregistré : la vue garde ses trois synthèses.
    await page.keyboard.press("Escape");
    await expect(fenetre(page)).toBeHidden();
    await expect(page.getByRole("main", { name: "Synthèse" }).getByRole("article")).toHaveCount(3);
  });

  test("« Essayer » sans rien à signaler dans les canaux choisis", async ({ page, depart }) => {
    await ouvrirLesReglages(page, depart);
    await fenetre(page).getByRole("button", { name: "Tout décocher" }).click();
    await fenetre(page).getByRole("checkbox", { name: "#général" }).check();
    await fenetre(page).getByRole("button", { name: "Essayer" }).click();
    await expect(fenetre(page).getByRole("status").filter({ hasText: "Rien à signaler sur les dernières 24 heures." })).toBeVisible();
    await expect(fenetre(page).getByRole("article")).toHaveCount(0);
  });

  test("les canaux : un message direct n'est pas proposé, et celui des réglages est dit non lu, avec sa raison", async ({ page, depart }) => {
    await ouvrirLesReglages(page, depart);
    await expect(fenetre(page).getByRole("checkbox", { name: "Marie Lefèvre" })).toHaveCount(0);
    await expect(fenetre(page)).toContainText(/Non proposés, la synthèse ne les lit pas\s: 4 messages directs, 2 salons ouverts aux externes\./);
    await expect(fenetre(page).getByText("Canaux des réglages que la synthèse ne lit pas")).toBeVisible();
    await expect(fenetre(page).getByRole("listitem").filter({ hasText: "Marie Lefèvre" })).toHaveText(/^Marie Lefèvre\s: message direct, jamais lu$/);
    // Les sept autres canaux des réglages restent cochés.
    await expect(fenetre(page).getByRole("status").filter({ hasText: "7 canaux cochés" })).toBeVisible();
    // Le canal exclu sort au prochain enregistrement : le moteur l'accepte.
    await fenetre(page).getByRole("button", { name: "Enregistrer" }).click();
    await expect(fenetre(page)).toBeHidden();
    await expect(page.locator(".toast")).toHaveText("Réglages de la Synthèse enregistrés.");
  });

  test("« Tous » : le moteur retient les canaux lisibles, et les réglages rouverts en disent le nombre", async ({ page, depart }) => {
    await ouvrirLesReglages(page, depart);
    const tous = fenetre(page).getByRole("radio", { name: /^Tous les canaux que la synthèse peut lire/ });
    // Avant le passage, la page dit combien de canaux la synthèse peut lire aujourd'hui.
    const nom = (await tous.evaluate((el) => el.closest("label")?.textContent ?? "")) as string;
    const lisibles = /(\d+) canaux aujourd’hui/.exec(nom)?.[1];
    expect(lisibles).toBeDefined();
    await tous.check();
    await fenetre(page).getByRole("button", { name: "Enregistrer" }).click();
    await expect(fenetre(page)).toBeHidden();
    await reglages(page).click();
    await expect(tous).toBeChecked();
    // Ce sont ceux que le moteur a retenus au passage : les mêmes.
    await expect(tous).toHaveAccessibleName(new RegExp(`${lisibles} canaux lus\\. Un canal rejoint plus tard n’est lu qu’une fois ajouté ici\\.`));
    // « Enregistrer » renvoie ce que le moteur a rangé, et il l'accepte.
    await fenetre(page).getByRole("button", { name: "Enregistrer" }).click();
    await expect(fenetre(page)).toBeHidden();
    await expect(page.locator(".toast")).toHaveText("Réglages de la Synthèse enregistrés.");
  });

  test("un changement non enregistré : fermer le dit avant de le perdre", async ({ page, depart }) => {
    await ouvrirLesReglages(page, depart);
    await fenetre(page).getByRole("radio", { name: /^À la demande/ }).check();
    await page.keyboard.press("Escape");
    await expect(fenetre(page).getByText("Vos changements ne sont pas enregistrés")).toBeVisible();
    await fenetre(page).getByRole("button", { name: "Continuer la saisie" }).click();
    await expect(fenetre(page).getByRole("radio", { name: /^À la demande/ })).toBeChecked();
    await fenetre(page).getByRole("button", { name: "Fermer", exact: true }).click();
    await fenetre(page).getByRole("button", { name: "Fermer sans enregistrer" }).click();
    await expect(fenetre(page)).toBeHidden();
    // Rien n'a été enregistré.
    await reglages(page).click();
    await expect(fenetre(page).getByRole("radio", { name: "Toutes les 2 heures" })).toBeChecked();
  });

  test("les raccourcis globaux, un changement non enregistré : la question d'abord, puis la cible", async ({ page, depart }) => {
    await ouvrirLesReglages(page, depart);
    await fenetre(page).getByRole("radio", { name: /^À la demande/ }).check();
    const question = fenetre(page).getByText("Vos changements ne sont pas enregistrés");
    // Sur Mac, la page laisse ⌘, à la barre des menus native, qui passe par `onMenu("settings")` :
    // le navigateur n'a pas ce menu, la touche n'y a pas d'objet. Les essais du magasin
    // (store.digest-setup.test.ts) posent la question pour chaque action du menu.
    const mac = process.platform === "darwin";
    const touches = ["ControlOrMeta+k", "ControlOrMeta+f", "ControlOrMeta+/", ...(mac ? [] : ["ControlOrMeta+,"])];
    for (const touche of touches) {
      await fenetre(page).getByLabel("Adresse du service").focus();
      await page.keyboard.press(touche);
      await expect(question, touche).toBeVisible();
      await expect(page.getByRole("dialog")).toHaveCount(1);
      await fenetre(page).getByRole("button", { name: "Continuer la saisie" }).click();
      await expect(question).toBeHidden();
    }
    // « Fermer sans enregistrer » : la fenêtre se ferme, sans message de plus ; l'agent refait alors son geste.
    await page.keyboard.press("ControlOrMeta+k");
    await expect(question).toBeVisible();
    await fenetre(page).getByRole("button", { name: "Fermer sans enregistrer" }).click();
    await expect(page.getByRole("dialog")).toHaveCount(0);
    await expect(page.locator(".toast")).toHaveCount(0);
    await page.keyboard.press("ControlOrMeta+k");
    await expect(page.getByRole("dialog", { name: "Aller à ou rechercher" })).toBeVisible();
  });

  test("« Désactiver et effacer » dit ce qui est effacé, puis retire la ligne « Synthèse »", async ({ page, depart }) => {
    await ouvrirLesReglages(page, depart);
    await fenetre(page).getByRole("button", { name: "Désactiver et effacer…" }).click();
    const question = fenetre(page).getByText(
      "Désactiver la Synthèse efface de cet appareil ses réglages, la clé du service et toutes les synthèses déjà écrites.",
    );
    await expect(question).toBeVisible();
    await expect(fenetre(page).getByRole("button", { name: "Annuler" })).toBeFocused();
    // Échap renonce à effacer, sans fermer les réglages.
    await page.keyboard.press("Escape");
    await expect(question).toBeHidden();
    await expect(fenetre(page)).toBeVisible();
    await expect(ligne(page)).toBeVisible();

    await fenetre(page).getByRole("button", { name: "Désactiver et effacer…" }).click();
    await fenetre(page).getByRole("button", { name: "Désactiver et effacer", exact: true }).click();
    await expect(fenetre(page)).toBeHidden();
    await expect(ligne(page)).toHaveCount(0);
    await expect(page.getByRole("main", { name: "Synthèse" })).toHaveCount(0);
    await expect(page.locator(".toast")).toHaveText(/^Synthèse désactivée\s: réglages, clé et synthèses effacés\.$/);
    // L'entrée du menu rouvre l'assistant, à sa première étape, sans rien de l'ancien réglage.
    await rouvrir(page);
    await expect(etape(page, "Ce qui sort de l’appareil")).toBeVisible();
    await expect(fenetre(page).getByRole("checkbox", { name: /^J’ai compris/ })).not.toBeChecked();
  });

  test("le moteur refuse d'enregistrer, puis de désactiver : ses messages restent dans la fenêtre", async ({ page, depart }) => {
    await ouvrirLesReglages(page, depart, "refus-synthese-reglages");
    await fenetre(page).getByRole("radio", { name: "Toutes les 4 heures" }).check();
    await fenetre(page).getByRole("button", { name: "Enregistrer" }).click();
    await expect(erreur(page)).toHaveText(/^Le moteur a refusé\s: le service de synthèse a refusé ces réglages\.$/);
    await fenetre(page).getByRole("button", { name: "Désactiver et effacer…" }).click();
    await fenetre(page).getByRole("button", { name: "Désactiver et effacer", exact: true }).click();
    await expect(erreur(page).filter({ hasText: "Le moteur a refusé" })).toHaveText(
      /^Le moteur a refusé\s: les données de la Synthèse n’ont pas pu être effacées\.$/,
    );
    await expect(ligne(page)).toBeVisible();
  });
});

test.describe("fenêtre de 320 px", () => {
  test.use({ viewport: { width: 320, height: 640 } });

  /** Les boutons de la fenêtre qui sortent de l'écran. */
  const sortis = (page: Page) =>
    fenetre(page).evaluate((el) =>
      [...el.querySelectorAll("button")]
        .filter((b) => {
          const r = b.getBoundingClientRect();
          return r.width > 0 && (r.left < 0 || r.right > document.documentElement.clientWidth);
        })
        .map((b) => b.textContent),
    );

  test("les boutons de l'assistant et de ses questions restent à l'écran", async ({ page, depart }) => {
    await ouvrirDemo(page, avec(depart, "synthese-assistant"));
    await page.evaluate(() => document.querySelector<HTMLElement>('button[aria-label="Mon compte"], button[title="Mon compte"]')?.click());
    await page.getByRole("menuitem", { name: "Synthèse…", exact: true }).click();
    await consentir(page);
    await saisirLeService(page);
    expect(await sortis(page)).toEqual([]);
    await avancer(page);
    await avancer(page);
    await avancer(page);
    await expect(fenetre(page).getByRole("button", { name: "Reconstruire depuis mes réponses" })).toBeVisible();
    expect(await sortis(page)).toEqual([]);
    // La question de la consigne, et ses deux boutons.
    await fenetre(page).getByLabel("Consigne").fill("Ma consigne.");
    await fenetre(page).getByRole("button", { name: "Reconstruire depuis mes réponses" }).click();
    await expect(fenetre(page).getByRole("button", { name: "Garder la mienne" })).toBeVisible();
    expect(await sortis(page)).toEqual([]);
  });

  test("les boutons des réglages restent à l'écran", async ({ page, depart }) => {
    await ouvrirDemo(page, avec(depart, "synthese"));
    await page.evaluate(() => document.querySelector<HTMLElement>('button[aria-label="Mon compte"], button[title="Mon compte"]')?.click());
    await page.getByRole("menuitem", { name: "Synthèse…", exact: true }).click();
    await expect(fenetre(page).getByRole("button", { name: "Désactiver et effacer…" })).toBeVisible();
    await expect(fenetre(page).getByRole("button", { name: "Changer la clé…" })).toBeVisible();
    expect(await sortis(page)).toEqual([]);
    await fenetre(page).getByRole("button", { name: "Désactiver et effacer…" }).click();
    await expect(fenetre(page).getByRole("button", { name: "Désactiver et effacer", exact: true })).toBeVisible();
    expect(await sortis(page)).toEqual([]);
    // La question de fermeture, et ses deux longs boutons.
    await fenetre(page).getByRole("button", { name: "Annuler" }).click();
    await fenetre(page).getByRole("radio", { name: /^À la demande/ }).check();
    await page.keyboard.press("Escape");
    await expect(fenetre(page).getByRole("button", { name: "Fermer sans enregistrer" })).toBeVisible();
    expect(await sortis(page)).toEqual([]);
  });
});

test.describe("réglages : l'essai, la fermeture, les canaux quittés", () => {
  const reglages = (page: Page) => page.getByRole("main", { name: "Synthèse" }).getByRole("button", { name: "Réglages" });
  const B = "https://autre-service.exemple.fr/v1";

  async function ouvrirLesReglages(page: Page, depart: string, ...drapeaux: string[]) {
    await ouvrirDemo(page, avec(depart, "synthese", ...drapeaux));
    await ligne(page).click();
    await reglages(page).click();
    await expect(titreReglages(page)).toBeVisible();
  }

  test("la synthèse d'essai s'efface quand les canaux changent, ou la consigne", async ({ page, depart }) => {
    await ouvrirLesReglages(page, depart);
    const essayer = fenetre(page).getByRole("button", { name: "Essayer" });
    await essayer.click();
    await expect(fenetre(page).getByRole("article")).toHaveCount(1);
    await fenetre(page).getByRole("checkbox", { name: "#général" }).uncheck();
    await expect(fenetre(page).getByRole("article")).toHaveCount(0);
    // La consigne retouchée après un nouvel essai : il s'efface aussi.
    await essayer.click();
    await expect(fenetre(page).getByRole("article")).toHaveCount(1);
    await fenetre(page).getByLabel("Consigne").fill("Ne retiens que les incidents.");
    await expect(fenetre(page).getByRole("article")).toHaveCount(0);
  });

  test("la consigne changée pendant l'essai : sa réponse n'est pas montrée, et « Essayer » redevient possible", async ({ page, depart }) => {
    await ouvrirLesReglages(page, depart);
    const essayer = fenetre(page).getByRole("button", { name: "Essayer" });
    await page.clock.pauseAt(new Date(Date.now() + 2000));
    await essayer.click();
    await expect(fenetre(page).getByRole("status").filter({ hasText: "Essai en cours…" })).toBeVisible();
    await fenetre(page).getByLabel("Consigne").fill("Ne retiens que les incidents.");
    await expect(fenetre(page).getByRole("status").filter({ hasText: "Essai en cours…" })).toHaveCount(0);
    await passer(page, 1500);
    await expect(fenetre(page).getByRole("article")).toHaveCount(0);
    await expect(essayer).not.toHaveAttribute("aria-disabled");
    // Le nouvel essai, lui, aboutit.
    await essayer.click();
    await passer(page, 1500);
    await expect(fenetre(page).getByRole("article")).toHaveCount(1);
  });

  test("l'essai montré s'efface quand l'adresse change ; changée pendant l'essai, sa réponse n'est pas montrée", async ({ page, depart }) => {
    await ouvrirLesReglages(page, depart);
    const essayer = fenetre(page).getByRole("button", { name: "Essayer" });
    await essayer.click();
    await expect(fenetre(page).getByRole("article")).toHaveCount(1);
    await fenetre(page).getByLabel("Adresse du service").fill(B);
    await expect(fenetre(page).getByRole("article")).toHaveCount(0);

    await fenetre(page).getByLabel("Adresse du service").fill("https://modeles.exemple.fr/v1");
    await page.clock.pauseAt(new Date(Date.now() + 2000));
    await essayer.click();
    await expect(fenetre(page).getByRole("status").filter({ hasText: "Essai en cours…" })).toBeVisible();
    await fenetre(page).getByLabel("Adresse du service").fill(B);
    await passer(page, 1500);
    await expect(fenetre(page).getByRole("article")).toHaveCount(0);
    await expect(fenetre(page).getByRole("status").filter({ hasText: "Essai en cours…" })).toHaveCount(0);
  });

  test("fermer pendant « Enregistrer » : pas de « changements non enregistrés », et l'enregistrement est dit", async ({ page, depart }) => {
    await ouvrirLesReglages(page, depart);
    await fenetre(page).getByRole("checkbox", { name: "#support-utilisateurs" }).check();
    await page.clock.pauseAt(new Date(Date.now() + 2000));
    await fenetre(page).getByRole("button", { name: "Enregistrer" }).click();
    await page.keyboard.press("Escape");
    await expect(fenetre(page)).toBeHidden();
    await passer(page, 1000);
    await expect(page.locator(".toast")).toHaveText("Réglages de la Synthèse enregistrés.");
    await reglages(page).click();
    await expect(fenetre(page).getByRole("checkbox", { name: "#support-utilisateurs" })).toBeChecked();
  });

  test("fermée pendant « Enregistrer » après une saisie faite depuis le clic : la perte est dite, et l'issue ne l'efface pas", async ({ page, depart }) => {
    await ouvrirLesReglages(page, depart);
    const modele = fenetre(page).getByRole("textbox", { name: "Modèle" });
    await modele.fill("modele-change-1");
    await page.clock.pauseAt(new Date(Date.now() + 2000));
    await fenetre(page).getByRole("button", { name: "Enregistrer" }).click();
    await modele.fill("modele-change-2");
    await page.keyboard.press("Escape");
    await expect(fenetre(page)).toBeHidden();
    const perte = "Les réglages de la Synthèse se sont fermés\u00a0: ce que vous avez changé depuis le clic n’a pas été pris en compte.";
    await expect(page.locator(".toast")).toHaveText(perte);
    await passer(page, 1000);
    await expect(page.locator(".toast")).toHaveText(`Réglages de la Synthèse enregistrés. ${perte}`);
    await page.clock.resume();
    await reglages(page).click();
    await expect(modele).toHaveValue("modele-change-1");
  });

  test("une saisie faite pendant « Enregistrer » : la fenêtre reste et le dit, sans annoncer « enregistrés »", async ({ page, depart }) => {
    await ouvrirLesReglages(page, depart);
    await fenetre(page).getByRole("radio", { name: "Toutes les 4 heures" }).check();
    await page.clock.pauseAt(new Date(Date.now() + 2000));
    await fenetre(page).getByRole("button", { name: "Enregistrer" }).click();
    await fenetre(page).getByRole("radio", { name: /^À la demande/ }).check();
    await passer(page, 1000);
    await expect(fenetre(page).getByText("Les réglages ont été enregistrés tels qu’ils étaient au clic.")).toBeVisible();
    await expect(page.locator(".toast")).toHaveCount(0);
    await expect(fenetre(page).getByRole("radio", { name: /^À la demande/ })).toBeChecked();
    await fenetre(page).getByRole("button", { name: "Enregistrer" }).click();
    await passer(page, 1000);
    await expect(fenetre(page)).toBeHidden();
    await reglages(page).click();
    await expect(fenetre(page).getByRole("radio", { name: /^À la demande/ })).toBeChecked();
  });

  test("pendant l'effacement : « Annuler » ne fait pas croire qu'on a renoncé, et l'effacement est dit fenêtre fermée", async ({ page, depart }) => {
    await ouvrirLesReglages(page, depart);
    await fenetre(page).getByRole("button", { name: "Désactiver et effacer…" }).click();
    await page.clock.pauseAt(new Date(Date.now() + 2000));
    await fenetre(page).getByRole("button", { name: "Désactiver et effacer", exact: true }).click();
    const annuler = fenetre(page).getByRole("button", { name: "Annuler" });
    await expect(annuler).toHaveAttribute("aria-disabled", "true");
    await annuler.focus();
    await page.keyboard.press("Enter");
    await expect(fenetre(page).getByText("Désactiver la Synthèse efface de cet appareil")).toBeVisible();
    // Échap ferme la fenêtre : l'effacement est parti, et son issue sera dite.
    await page.keyboard.press("Escape");
    await expect(fenetre(page)).toBeHidden();
    await passer(page, 1000);
    await expect(page.locator(".toast")).toHaveText(/^Synthèse désactivée\s: réglages, clé et synthèses effacés\.$/);
    await expect(ligne(page)).toHaveCount(0);
  });

  test("l'effacement refusé après la fermeture est dit", async ({ page, depart }) => {
    await ouvrirLesReglages(page, depart, "refus-synthese-reglages");
    await fenetre(page).getByRole("button", { name: "Désactiver et effacer…" }).click();
    await page.clock.pauseAt(new Date(Date.now() + 2000));
    await fenetre(page).getByRole("button", { name: "Désactiver et effacer", exact: true }).click();
    await page.keyboard.press("Escape");
    await expect(fenetre(page)).toBeHidden();
    await passer(page, 1000);
    await expect(page.locator(".toast")).toHaveText(
      /^Synthèse\s: la désactivation a échoué \(les données de la Synthèse n’ont pas pu être effacées\.\)$/,
    );
    await expect(ligne(page)).toBeVisible();
  });

  test("la garde de fermeture, par chacune de ses entrées : Échap, « Annuler », le fond, la croix", async ({ page, depart }) => {
    await ouvrirLesReglages(page, depart);
    const question = fenetre(page).getByText("Vos changements ne sont pas enregistrés");
    const rester = fenetre(page).getByRole("button", { name: "Continuer la saisie" });
    await fenetre(page).getByRole("radio", { name: /^À la demande/ }).check();
    await page.keyboard.press("Escape");
    await expect(question).toBeVisible();
    await rester.click();
    const annuler = fenetre(page).getByRole("button", { name: "Annuler" });
    await annuler.focus();
    await page.keyboard.press("Enter");
    await expect(question).toBeVisible();
    await auClavier(page, rester);
    await expect(annuler).toBeFocused();
    await page.locator(".overlay").click({ position: { x: 5, y: 5 } });
    await expect(question).toBeVisible();
    await rester.click();
    await fenetre(page).getByRole("button", { name: "Fermer", exact: true }).click();
    await expect(question).toBeVisible();
    await fenetre(page).getByRole("button", { name: "Fermer sans enregistrer" }).click();
    await expect(fenetre(page)).toBeHidden();
  });

  test("renoncer à effacer rend le focus à « Désactiver et effacer… », par « Annuler » comme par Échap", async ({ page, depart }) => {
    await ouvrirLesReglages(page, depart);
    const effacer = fenetre(page).getByRole("button", { name: "Désactiver et effacer…" });
    await auClavier(page, effacer);
    await auClavier(page, fenetre(page).getByRole("button", { name: "Annuler" }));
    await expect(effacer).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(fenetre(page).getByRole("button", { name: "Annuler" })).toBeFocused();
    await page.keyboard.press("Escape");
    await expect(effacer).toBeFocused();
  });

  test("un canal quitté sort des canaux cochés, sans fausse question à la fermeture, et « Enregistrer » passe", async ({ page, depart }) => {
    await ouvrirDemo(page, avec(depart, "synthese"));
    // #annonces fait partie des canaux lus : on le quitte.
    await page.getByRole("navigation", { name: "Canaux" }).getByRole("button", { name: /^annonces/ }).click();
    await page.getByRole("main").getByRole("button", { name: "#annonces", exact: true }).click();
    await page.getByRole("menuitem", { name: "Quitter le canal" }).click();
    await page.getByRole("button", { name: "Quitter le canal" }).click();
    await ligne(page).click();
    await reglages(page).click();
    // Sept canaux lisibles dans les réglages (le message direct n'en est pas), moins celui quitté.
    await expect(fenetre(page).getByRole("status").filter({ hasText: "6 canaux cochés" })).toBeVisible();
    await expect(fenetre(page).getByRole("checkbox", { name: "#annonces" })).toHaveCount(0);
    // Rien n'a été touché : Échap ferme sans question.
    await page.keyboard.press("Escape");
    await expect(fenetre(page)).toBeHidden();
    // Tout décoché, la page dit qu'il faut un canal, et le dit vrai : aucun canal caché ne reste coché.
    await reglages(page).click();
    await fenetre(page).getByRole("button", { name: "Tout décocher" }).click();
    await expect(fenetre(page).getByRole("button", { name: "Enregistrer" })).toBeDisabled();
    await fenetre(page).getByRole("checkbox", { name: "#général" }).check();
    await fenetre(page).getByRole("button", { name: "Enregistrer" }).click();
    await expect(fenetre(page)).toBeHidden();
    await expect(page.locator(".toast")).toHaveText("Réglages de la Synthèse enregistrés.");
  });

  test("un canal quitté sort des réglages : « Enregistrer » sans rien toucher d'autre passe", async ({ page, depart }) => {
    await ouvrirDemo(page, avec(depart, "synthese"));
    await page.getByRole("navigation", { name: "Canaux" }).getByRole("button", { name: /^annonces/ }).click();
    await page.getByRole("main").getByRole("button", { name: "#annonces", exact: true }).click();
    await page.getByRole("menuitem", { name: "Quitter le canal" }).click();
    await page.getByRole("button", { name: "Quitter le canal" }).click();
    await ligne(page).click();
    await reglages(page).click();
    await fenetre(page).getByRole("radio", { name: "Toutes les 4 heures" }).check();
    await fenetre(page).getByRole("button", { name: "Enregistrer" }).click();
    await expect(fenetre(page)).toBeHidden();
    await expect(page.locator(".toast")).toHaveText("Réglages de la Synthèse enregistrés.");
  });

  test("le refus d'un essai causé par l'heure ne survit pas à l'heure corrigée", async ({ page, depart }) => {
    await ouvrirLesReglages(page, depart);
    await fenetre(page).getByRole("radio", { name: "Une fois par jour" }).check();
    await fenetre(page).getByLabel("Heure de la synthèse").fill("");
    await fenetre(page).getByRole("button", { name: "Essayer" }).click();
    const refus = fenetre(page).getByText(/L’essai a échoué\s: l’heure de la synthèse est illisible\./);
    await expect(refus).toBeVisible();
    await fenetre(page).getByLabel("Heure de la synthèse").fill("09:00");
    await expect(refus).toHaveCount(0);
  });

  test("« Une fois par jour » sans heure : « Enregistrer » attend l'heure, et le dit", async ({ page, depart }) => {
    await ouvrirLesReglages(page, depart);
    await fenetre(page).getByRole("radio", { name: "Une fois par jour" }).check();
    const enregistrer = fenetre(page).getByRole("button", { name: "Enregistrer" });
    await expect(enregistrer).toBeEnabled();
    await fenetre(page).getByLabel("Heure de la synthèse").fill("");
    await expect(enregistrer).toBeDisabled();
    await expect(enregistrer).toHaveAccessibleDescription("Choisissez l’heure de la synthèse.");
  });

  test("le moteur de synthèse à télécharger de nouveau : il part seul à l'ouverture, sans prendre le focus", async ({ page, depart }) => {
    await ouvrirDemo(page, avec(depart, "synthese", "synthese-moteur-absent"));
    await ligne(page).click();
    // L'horloge arrêtée avant les réglages (#1999) : le téléchargement simulé (1,5 s), qui part à leur
    // ouverture, n'avance qu'à `passer`. Sur une machine lente, il était fini avant d'être vu.
    await page.clock.pauseAt(new Date(Date.now() + 2000));
    await reglages(page).click();
    await expect(titreReglages(page)).toBeVisible();
    await expect(fenetre(page).getByRole("button", { name: /^Télécharger/ })).toHaveCount(0);
    await expect(fenetre(page).getByText("Téléchargement du moteur de synthèse (iterion)…")).toBeVisible();
    // À chaque pas du téléchargement, l'état du moteur ne prend pas le focus.
    for (let reste = 2000; reste > 0; reste -= 100) {
      await passer(page, 100);
      await expect(etatDuMoteur(page)).not.toBeFocused();
    }
    await expect(fenetre(page).getByText("Le moteur de synthèse (iterion) est téléchargé (version 0.0.0-demo).")).toBeVisible();
    await expect(etatDuMoteur(page)).not.toBeFocused();
  });

  test("le moteur de synthèse à télécharger de nouveau, un échec : « Réessayer », puis le focus va à son état, pas en haut de la fenêtre", async ({
    page,
    depart,
  }) => {
    await ouvrirLesReglages(page, depart, "synthese-moteur-absent", "refus-synthese-moteur");
    await expect(erreur(page)).toHaveText(ECHEC);
    await auClavier(page, fenetre(page).getByRole("button", { name: "Réessayer" }));
    const etat = fenetre(page).getByText("Le moteur de synthèse (iterion) est téléchargé");
    await expect(etat).toBeVisible();
    await expect(etat).toBeFocused();
  });
});

test.describe("la Synthèse illisible pour le moteur", () => {
  test("la fenêtre s'ouvre quand même : « Réessayer », puis « Désactiver et effacer » rend l'assistant", async ({ page, depart }) => {
    await ouvrir(page, depart, "synthese-illisible");
    await expect(fenetre(page).getByRole("alert").filter({ hasText: /\S/ })).toHaveText(
      /^Le moteur ne peut pas lire la Synthèse\s: synthèses rangées illisibles/,
    );
    await expect(ligne(page)).toHaveCount(0);
    expect(await sansNom(fenetre(page))).toEqual([]);
    await fenetre(page).getByRole("button", { name: "Réessayer" }).click();
    await expect(fenetre(page).getByText("Le moteur ne peut pas lire la Synthèse")).toBeVisible();
    await fenetre(page).getByRole("button", { name: "Désactiver et effacer…" }).click();
    await expect(fenetre(page).getByText("Désactiver la Synthèse efface de cet appareil")).toBeVisible();
    await fenetre(page).getByRole("button", { name: "Désactiver et effacer", exact: true }).click();
    await expect(fenetre(page)).toBeHidden();
    await expect(page.locator(".toast")).toHaveText(/^Synthèse désactivée/);
    await rouvrir(page);
    await expect(etape(page, "Ce qui sort de l’appareil")).toBeFocused();
  });

  test("« Réessayer » relit le moteur : relue, la Synthèse retrouve sa fenêtre", async ({ page, depart }) => {
    await ouvrir(page, depart, "synthese-illisible");
    const illisible = fenetre(page).getByText("Le moteur ne peut pas lire la Synthèse");
    await fenetre(page).getByRole("button", { name: "Réessayer" }).click();
    await expect(illisible).toBeVisible();
    // La seconde lecture aboutit : la fenêtre redevient l'assistant.
    await fenetre(page).getByRole("button", { name: "Réessayer" }).click();
    await expect(etape(page, "Ce qui sort de l’appareil")).toBeFocused();
    await expect(illisible).toHaveCount(0);
  });
});

// ------------------------------------------------------------------ ce qui arrive devant la fenêtre

/** Joint des fichiers à la zone de saisie, comme le ferait le sélecteur du système. */
async function joindre(page: Page, fichiers: { nom: string; type: string }[]) {
  await page.getByRole("main").locator('input[type="file"]').evaluate((champ: HTMLInputElement, liste) => {
    const transfert = new DataTransfer();
    for (const { nom, type } of liste) transfert.items.add(new File(["octets"], nom, { type }));
    champ.files = transfert.files;
    champ.dispatchEvent(new Event("change", { bubbles: true }));
  }, fichiers);
}

const PERDUS = /Les réglages de la Synthèse se sont fermés\s: vos changements n’ont pas été enregistrés\.$/;

test("la question « Envoyer ce fichier quand même ? », arrivée pendant l'assistant, le remplace comme toute fenêtre, sans rien perdre, et le texte part", async ({ page, depart }) => {
  await ouvrirDemo(page, avec(depart, "synthese-assistant"));
  const saisie = page.getByRole("main").getByRole("textbox", { name: "Message dans #général" });
  const question = page.getByRole("alertdialog", { name: /^Envoyer ce fichier quand même\s\?$/ });
  const TEXTE = "Texte envoyé avec la photo brute, essai 1023";
  await joindre(page, [
    { nom: "releve.pdf", type: "application/pdf" },
    { nom: "photo-brute.dng", type: "image/x-adobe-dng" },
  ]);
  await saisie.fill(TEXTE);
  await page.clock.pauseAt(new Date(Date.now() + 2000));
  await saisie.press("Enter");
  // Pendant l'envoi, l'agent ouvre l'assistant et remplit le service.
  await rouvrir(page);
  await consentir(page);
  await saisirLeService(page);
  // L'envoi du PDF finit : la photo brute attend l'accord de l'agent, et sa question est devant lui.
  await passer(page, 1500);
  await expect(question).toBeVisible();
  await expect(fenetre(page)).toHaveCount(0);
  // L'assistant garde ses réponses : aucune perte n'est à dire.
  await expect(page.locator(".toast")).toHaveCount(0);
  await question.getByRole("button", { name: "Envoyer quand même" }).focus();
  await page.keyboard.press("Enter");
  // La lecture du fichier est asynchrone : les minuteries de l'envoi ne démarrent qu'après elle.
  await page.clock.resume();
  await expect(page.getByRole("main").locator(".msg", { hasText: TEXTE })).toHaveCount(1);
  // L'assistant rouvert retrouve les réponses.
  await rouvrir(page);
  await expect(etape(page, "Le service")).toBeFocused();
  await expect(fenetre(page).getByLabel("Adresse du service")).toHaveValue(ADRESSE);
});

test("une conversation qui s'ouvre pendant les réglages les ferme, comme toute fenêtre, et c'est dit", async ({ page, depart }) => {
  await ouvrirDemo(page, avec(depart, "synthese"));
  await page.getByRole("navigation", { name: "Canaux" }).getByRole("button", { name: "Nouveau message", exact: true }).click();
  const nouveau = page.getByRole("dialog", { name: "Nouveau message" });
  await nouveau.getByRole("searchbox", { name: "Nom ou adresse e-mail" }).fill("camille");
  await nouveau.locator(".browse-row").filter({ hasText: "Camille Roux" }).getByRole("button", { name: "Écrire" }).click();
  const premier = page.getByRole("textbox", { name: "Message à Camille Roux" });
  await premier.fill("Bonjour Camille");
  await page.clock.pauseAt(new Date(Date.now() + 2000));
  await premier.press("Enter");
  // Pendant que la conversation se crée, l'agent ouvre les réglages et change le rythme.
  await rouvrir(page);
  await fenetre(page).getByRole("radio", { name: /^À la demande/ }).check();
  await passer(page, 1000);
  // La conversation créée s'ouvre : les réglages ne sont plus à l'écran, et un message le dit.
  await expect(fenetre(page)).toHaveCount(0);
  await expect(page.locator(".toast")).toHaveText(PERDUS);
});

test.describe("« Suivant » à la souris pendant le téléchargement du moteur de synthèse", () => {
  // Assez haut pour que l'étape du service tienne à l'écran, bouton compris.
  test.use({ viewport: { width: 1280, height: 1000 } });

  test("le bouton ne bouge pas sous le pointeur, du départ du téléchargement à sa fin ; un clic de souris passe à l'étape suivante", async ({ page, depart }) => {
    await ouvrir(page, depart, "synthese-assistant");
    await consentir(page, { horloge: true });
    await saisirLeService(page);
    await expect(barre(page)).toBeVisible();
    const place = async () => {
      const b = await suivant(page).boundingBox();
      return b && `${Math.round(b.x)},${Math.round(b.y)} ${Math.round(b.width)}x${Math.round(b.height)}`;
    };
    const depuis = await suivant(page).boundingBox();
    const x = depuis!.x + depuis!.width / 2;
    const y = depuis!.y + depuis!.height / 2;
    /** Ce qui est sous le pointeur : le bouton « Suivant », ou autre chose. */
    const sousLePointeur = () =>
      page.evaluate(([px, py]) => document.elementFromPoint(px, py)?.closest("button")?.textContent?.trim() ?? "autre chose", [x, y]);
    const initiale = await place();
    await page.mouse.move(x, y);
    const places = new Set([await place()]);
    const sous = new Set([await sousLePointeur()]);
    // Chaque annonce d'avancée (25, 50, 75, 100 %), puis la fin du téléchargement.
    for (let pas = 0; pas < 17; pas++) {
      await page.clock.runFor(100);
      places.add(await place());
      sous.add(await sousLePointeur());
    }
    await expect(fenetre(page)).toContainText("Le moteur de synthèse (iterion) est téléchargé");
    expect([...places]).toEqual([initiale]);
    expect([...sous]).toEqual(["Suivant"]);
    // Le clic, à la souris, là où le pointeur attendait.
    await page.mouse.down();
    await page.mouse.up();
    await expect(etape(page, "Les canaux")).toBeFocused();
  });

  test("un clic de souris sur « Suivant » pendant le téléchargement, juste après une annonce d'avancée, passe à l'étape suivante", async ({ page, depart }) => {
    await ouvrir(page, depart, "synthese-assistant");
    await consentir(page, { horloge: true });
    await saisirLeService(page);
    const depuis = await suivant(page).boundingBox();
    await page.mouse.move(depuis!.x + depuis!.width / 2, depuis!.y + depuis!.height / 2);
    for (let pas = 0; pas < 4; pas++) await page.clock.runFor(100);
    await expect(fenetre(page).getByText(/^25\s%$/)).toBeVisible();
    await page.mouse.down();
    await page.mouse.up();
    await expect(etape(page, "Les canaux")).toBeFocused();
  });

  test("le téléchargement qui échoue à mi-course ne pousse pas « Suivant » hors du pointeur, ni « Réessayer » ; un clic de souris passe à l'étape suivante", async ({
    page,
    depart,
  }) => {
    await ouvrir(page, depart, "synthese-assistant", "refus-synthese-moteur");
    await consentir(page, { horloge: true });
    await saisirLeService(page);
    await expect(barre(page)).toBeVisible();
    const depuis = await suivant(page).boundingBox();
    await page.mouse.move(depuis!.x + depuis!.width / 2, depuis!.y + depuis!.height / 2);
    // 25 %, 50 %, puis l'échec.
    for (let pas = 0; pas < 10; pas++) await page.clock.runFor(100);
    await expect(erreur(page)).toHaveText(ECHEC);
    await expect(fenetre(page).getByRole("button", { name: "Réessayer" })).toBeVisible();
    const apres = await suivant(page).boundingBox();
    // Le message prend la place de la présentation et de la ligne d'état, « Réessayer » celle de la barre.
    expect(apres!.y).toBe(depuis!.y);
    await page.mouse.down();
    await page.mouse.up();
    await expect(etape(page, "Les canaux")).toBeFocused();
  });
});

test.describe("canaux rejoints depuis, à confirmer (#1023)", () => {
  const reglages = (page: Page) => page.getByRole("main", { name: "Synthèse" }).getByRole("button", { name: "Réglages" });
  const ajouter = (page: Page) => fenetre(page).getByRole("button", { name: /^Ajouter / });
  /** Le haut de chaque bouton « Ajouter », dans l'ordre : ce qui glisserait sous le pointeur. */
  const hauts = async (page: Page) => {
    const boites = await Promise.all((await ajouter(page).all()).map((b) => b.boundingBox()));
    return boites.map((b) => Math.round(b?.y ?? -1));
  };
  /** Les réglages ouverts, « Tous » rangé, des canaux rejoints depuis à confirmer. */
  async function ouvrir(page: Page, ...drapeaux: string[]) {
    await ouvrirDemo(page, avec("/?synthese", "synthese-a-confirmer", ...drapeaux));
    await ligne(page).click();
    await reglages(page).click();
    await expect(titreReglages(page)).toBeVisible();
    await expect(ajouter(page).nth(1)).toBeVisible();
  }

  test("« Ajouter » refusé, puis réessayé au même endroit : le même canal, les rangées n'ont pas bougé", async ({ page }) => {
    await ouvrir(page, "refus-synthese-canal");
    const cible = ajouter(page).nth(1);
    // La fenêtre défile : le pointeur se pose sur le bouton à l'écran.
    await cible.scrollIntoViewIfNeeded();
    const avant = await hauts(page);
    const nom = ((await cible.getAttribute("aria-label")) ?? "").replace(/^Ajouter /, "");
    const dessus = await ajouter(page).nth(0).getAttribute("aria-label");
    const boite = await cible.boundingBox();
    if (!boite) throw new Error("pas de bouton « Ajouter » à l'écran");
    const x = boite.x + boite.width / 2;
    const y = boite.y + boite.height / 2;
    await page.mouse.click(x, y);
    await expect(erreur(page)).toContainText("Réessayez dans un instant");
    // Le refus paraît sous les rangées : aucune n'a glissé sous le pointeur.
    expect(await hauts(page)).toEqual(avant);
    await page.mouse.click(x, y);
    await expect(fenetre(page).getByRole("button", { name: `${nom} ajouté aux canaux lus` })).toBeVisible();
    // La rangée du dessus attend toujours, et rien n'a bougé à l'acceptation non plus.
    await expect(fenetre(page).getByRole("button", { name: dessus ?? "" })).not.toHaveAttribute("aria-disabled", "true");
    expect((await hauts(page)).slice(0, 1)).toEqual(avant.slice(0, 1));
  });

  test("la hauteur du choix « Tous », au-dessus des rangées, ne dépend pas de son compte, à toute largeur", async ({ page }) => {
    await ouvrir(page);
    const choix = fenetre(page).locator("label").filter({ hasText: /^Tous les canaux que la synthèse peut lire/ });
    // La largeur du choix aux deux bouts : fenêtre de 320 px, puis de 1100 px.
    await page.setViewportSize({ width: 320, height: 800 });
    const etroit = await choix.evaluate((label) => label.getBoundingClientRect().width);
    await page.setViewportSize({ width: 1100, height: 800 });
    const large = await choix.evaluate((label) => label.getBoundingClientRect().width);
    // Entre les deux, pixel par pixel, en une fois : le retour à la ligne ne dépend que de la largeur
    // du choix. Une copie au compte plus long, posée à côté, doit garder la même hauteur.
    const ecarts = await choix.evaluate(
      (label, [min, max]) => {
        const copie = label.cloneNode(true) as HTMLElement;
        const textes = document.createTreeWalker(copie, NodeFilter.SHOW_TEXT);
        for (let t = textes.nextNode(); t; t = textes.nextNode()) t.textContent = (t.textContent ?? "").replace(/\d+(?= can(?:al|aux) )/, "1000");
        label.after(copie);
        const trouves: string[] = [];
        for (let largeur = Math.floor(min); largeur <= Math.ceil(max); largeur++) {
          label.style.width = copie.style.width = `${largeur}px`;
          const [ici, plusLong] = [label.getBoundingClientRect().height, copie.getBoundingClientRect().height];
          if (ici !== plusLong) trouves.push(`${largeur} px : ${ici} → ${plusLong}`);
        }
        copie.remove();
        label.style.width = "";
        return trouves;
      },
      [etroit, large],
    );
    expect(ecarts).toEqual([]);
  });

  test("l'essai montré, la fenêtre défilée : « Ajouter » l'efface sans ramener le défilement, les rangées restent sous le pointeur", async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 1200 });
    await ouvrir(page);
    await fenetre(page).getByRole("button", { name: "Essayer" }).click();
    const essai = fenetre(page).getByText("Synthèse d’essai, non enregistrée");
    await expect(essai).toBeVisible();
    const cible = ajouter(page).nth(1);
    const nom = ((await cible.getAttribute("aria-label")) ?? "").replace(/^Ajouter /, "");
    // Défilée vers le bas : la rangée près du haut de l'écran, l'essai dessous.
    await cible.evaluate((el) => el.scrollIntoView({ block: "start" }));
    const defile = () => page.locator(".overlay").evaluate((el) => el.scrollTop);
    const avant = await defile();
    expect(avant).toBeGreaterThan(0);
    const autres = async () => (await hauts(page)).filter((_, i) => i !== 1);
    const [premiere] = await autres();
    const boite = await cible.boundingBox();
    if (!boite) throw new Error("pas de bouton « Ajouter » à l'écran");
    await page.mouse.click(boite.x + boite.width / 2, boite.y + boite.height / 2);
    await expect(fenetre(page).getByRole("button", { name: `${nom} ajouté aux canaux lus` })).toBeVisible();
    // L'essai effacé, la fenêtre ne raccourcit pas : son défilement ne recule pas, rien ne descend.
    await expect(essai).toHaveCount(0);
    expect(await defile()).toBe(avant);
    expect((await hauts(page))[0]).toBe(premiere);
  });

  test("« Ajouté » garde la largeur d'« Ajouter » : le nom de la rangée ne perd pas de ligne", async ({ page }) => {
    await ouvrir(page);
    const cible = ajouter(page).nth(0);
    const nom = ((await cible.getAttribute("aria-label")) ?? "").replace(/^Ajouter /, "");
    const avant = (await cible.boundingBox())?.width;
    await cible.click();
    const fait = fenetre(page).getByRole("button", { name: `${nom} ajouté aux canaux lus` });
    await expect(fait).toHaveText("Ajouté");
    expect((await fait.boundingBox())?.width).toBe(avant);
  });

  test("la fenêtre des réglages, élargie, ne garde pas la hauteur qu'elle avait étroite", async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 800 });
    await ouvrir(page);
    const corps = fenetre(page).locator(".dialog-body");
    const large = await corps.evaluate((el) => el.getBoundingClientRect().height);
    // La fenêtre ouverte, rétrécie : plus haute, elle relève sa hauteur tenue.
    await page.setViewportSize({ width: 320, height: 800 });
    await expect.poll(() => corps.evaluate((el) => parseFloat(el.style.minHeight || "0"))).toBeGreaterThan(large);
    await page.setViewportSize({ width: 1280, height: 800 });
    // La place gardée en plus de ce que le contenu demande à cette largeur.
    const vide = () =>
      corps.evaluate((el) => {
        const tenue = el.getBoundingClientRect().height;
        const gardee = el.style.minHeight;
        el.style.minHeight = "";
        const naturelle = el.getBoundingClientRect().height;
        el.style.minHeight = gardee;
        return Math.round(tenue - naturelle);
      });
    await expect.poll(vide).toBe(0);
  });

  test("un double-clic sur « Ajouter » ne range que sa rangée", async ({ page }) => {
    await ouvrir(page);
    const cible = ajouter(page).nth(0);
    const nom = ((await cible.getAttribute("aria-label")) ?? "").replace(/^Ajouter /, "");
    const suivante = await ajouter(page).nth(1).getAttribute("aria-label");
    await cible.scrollIntoViewIfNeeded();
    const boite = await cible.boundingBox();
    if (!boite) throw new Error("pas de bouton « Ajouter » à l'écran");
    const [x, y] = [boite.x + boite.width / 2, boite.y + boite.height / 2];
    // Le second appui du double-clic arrive après la réponse du moteur : le pire cas, au même endroit.
    await page.mouse.click(x, y);
    await expect(fenetre(page).getByRole("button", { name: `${nom} ajouté aux canaux lus` })).toBeVisible();
    await page.mouse.click(x, y, { clickCount: 2 });
    await expect(fenetre(page).getByRole("button", { name: suivante ?? "" })).not.toHaveAttribute("aria-disabled", "true");
    await expect(fenetre(page).getByRole("status").filter({ hasText: `${nom} ajouté aux canaux lus.` })).toHaveCount(1);
  });
});
