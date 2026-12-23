// Synthèse : l'assistant d'activation et la fenêtre de réglages (#1023). La démo les propose avec
// `?synthese-assistant` (fonction pas encore activée, moteur de synthèse pas téléchargé) et avec
// `?synthese` (fonction activée) ; ses refus ont chacun leur drapeau. Sans drapeau, rien n'apparaît.
// Le vrai moteur, le vrai service et le vrai téléchargement ne passent pas ici.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, sansNom, test } from "../outils";

const avec = (depart: string, ...drapeaux: string[]) =>
  drapeaux.reduce((adresse, drapeau) => `${adresse}${adresse.includes("?") ? "&" : "?"}${drapeau}`, depart);
const ligne = (page: Page) => page.getByRole("navigation", { name: "Canaux" }).getByRole("button", { name: /^Synthèse/ });
const fenetre = (page: Page) => page.getByRole("dialog", { name: "Synthèse…" });
const etape = (page: Page, titre: string) => fenetre(page).getByRole("heading", { level: 2, name: titre });
const suivant = (page: Page) => fenetre(page).getByRole("button", { name: "Suivant" });
/**
 * « Suivant », au clavier. Pendant le téléchargement du moteur de synthèse, la fenêtre change de
 * hauteur à chaque annonce d'avancée : un clic visé juste avant tomberait à côté du bouton.
 */
async function avancer(page: Page) {
  await suivant(page).focus();
  await page.keyboard.press("Enter");
}
const erreur = (page: Page) => fenetre(page).getByRole("alert").filter({ hasText: /\S/ });

const ADRESSE = "https://modeles.exemple.fr";
const CLE = "cle-de-demonstration-1023";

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

/** De l'étape 1 à l'étape 2 : le consentement. */
async function consentir(page: Page) {
  await expect(etape(page, "Ce qui sort de l’appareil")).toBeVisible();
  await fenetre(page).getByRole("checkbox", { name: /^J’ai compris/ }).check();
  await avancer(page);
  await expect(etape(page, "Le service")).toBeFocused();
}

/** Remplit l'étape « Le service » : adresse, clé, modèle saisi à la main. */
async function saisirLeService(page: Page, modele = "modele-de-demonstration") {
  await fenetre(page).getByLabel("Adresse du service").fill(ADRESSE);
  await fenetre(page).getByLabel("Clé du service").fill(CLE);
  await fenetre(page).getByRole("textbox", { name: "Modèle" }).fill(modele);
}

/** Avance l'horloge arrêtée de la page, par petits pas. */
async function passer(page: Page, ms: number) {
  for (let reste = ms; reste > 0; reste -= 100) await page.clock.runFor(100);
}

async function telecharger(page: Page) {
  await fenetre(page).getByRole("button", { name: "Télécharger le moteur de synthèse (96 Mo)" }).click();
}

/** Des étapes 1 à 6, au plus court ; le moteur de synthèse est téléchargé en chemin. */
async function jusquAuRythme(page: Page) {
  await consentir(page);
  await saisirLeService(page);
  await telecharger(page);
  await avancer(page);
  await expect(etape(page, "Les canaux")).toBeFocused();
  await avancer(page);
  await expect(etape(page, "Ce qui compte pour vous")).toBeFocused();
  await avancer(page);
  await expect(etape(page, "La consigne")).toBeFocused();
  await avancer(page);
  await expect(etape(page, "Le rythme")).toBeFocused();
}

test("sans drapeau, le menu du compte ne propose pas la Synthèse", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const menu = await menuDuCompte(page);
  await expect(menu.getByRole("menuitem", { name: "Apparence" })).toBeVisible();
  await expect(menu.getByRole("menuitem", { name: /Synthèse/ })).toHaveCount(0);
  await expect(ligne(page)).toHaveCount(0);
});

test("l'assistant, de la première étape à la ligne « Synthèse »", async ({ page, depart }) => {
  // Six étapes d'affilée, puis les réglages : le plus long parcours du fichier.
  test.slow();
  await ouvrir(page, depart, "synthese-assistant");
  await expect(ligne(page)).toHaveCount(0);

  // 1. Ce qui sort de l'appareil : rien ne continue sans l'accord.
  await expect(fenetre(page)).toContainText("Activer la Synthèse, étape 1 sur 6");
  await expect(fenetre(page)).toContainText("le nom affiché de leur auteur, le nom du canal et l’heure, avec votre consigne");
  await expect(fenetre(page)).toContainText("l’adresse IP de ce poste");
  await expect(fenetre(page)).toContainText("qu’il s’agit d’Alpaga (sa version) et, par le fichier demandé, le système de l’ordinateur");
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

  // 2. Le service : la clé est masquée, « Vérifier » propose les modèles du service.
  await expect(fenetre(page)).toContainText("étape 2 sur 6");
  await expect(suivant(page)).toBeDisabled();
  await fenetre(page).getByLabel("Adresse du service").fill(ADRESSE);
  const cle = fenetre(page).getByLabel("Clé du service");
  await expect(cle).toHaveAttribute("type", "password");
  await expect(cle).toHaveAttribute("autocomplete", "off");
  await expect(cle).toHaveAttribute("required", "");
  await cle.fill(CLE);
  await expect(suivant(page)).toHaveAccessibleDescription("Choisissez ou saisissez un modèle.");
  await fenetre(page).getByRole("button", { name: "Vérifier" }).click();
  const modele = fenetre(page).getByRole("combobox", { name: "Modèle" });
  await expect(modele.getByRole("option")).toHaveText([
    "Choisir un modèle",
    "modele-de-demonstration",
    "modele-rapide",
    "modele-approfondi",
  ]);
  await expect(fenetre(page)).toContainText("3 modèles proposés par le service.");
  await modele.selectOption("modele-rapide");
  expect(await sansNom(fenetre(page))).toEqual([]);

  // Le moteur de synthèse se télécharge, et l'assistant n'attend pas sa fin.
  await expect(fenetre(page)).toContainText("Alpaga télécharge une fois depuis GitHub");
  await telecharger(page);
  await avancer(page);

  // 3. Les canaux : ceux d'équipe et les forums sont cochés, pas les conversations privées.
  await expect(etape(page, "Les canaux")).toBeFocused();
  await expect(fenetre(page).getByRole("radio", { name: /^Les canaux que je coche/ })).toBeChecked();
  await expect(fenetre(page).getByRole("checkbox", { name: "#général" })).toBeChecked();
  await expect(fenetre(page).getByRole("group", { name: "Conversations privées" }).getByRole("checkbox").first()).not.toBeChecked();
  for (const groupe of ["Direction du numérique", "Conversations privées"]) {
    await expect(fenetre(page).getByRole("group", { name: groupe })).toBeVisible();
  }
  await fenetre(page).getByRole("button", { name: "Tout décocher" }).click();
  await expect(fenetre(page).getByRole("checkbox", { checked: true })).toHaveCount(0);
  await expect(suivant(page)).toBeDisabled();
  await expect(suivant(page)).toHaveAccessibleDescription("Cochez au moins un canal.");
  await fenetre(page).getByRole("button", { name: "Tout cocher" }).click();
  await expect(fenetre(page).getByRole("checkbox", { checked: false })).toHaveCount(0);
  await fenetre(page).getByRole("radio", { name: /^Tous mes canaux, y compris ceux que je rejoindrai/ }).check();
  await expect(fenetre(page).getByRole("checkbox", { name: /^et mes conversations privées/ })).not.toBeChecked();
  await fenetre(page).getByRole("radio", { name: /^Les canaux que je coche/ }).check();
  // Les canaux cochés reviennent tels qu'ils étaient.
  await expect(fenetre(page).getByRole("checkbox", { checked: false })).toHaveCount(0);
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
  await reconstruire.click();
  await expect(fenetre(page).getByText("La consigne modifiée à la main sera remplacée par celle de vos réponses.")).toBeVisible();
  await expect(fenetre(page).getByLabel("Consigne")).toHaveCount(1);
  await fenetre(page).getByRole("button", { name: "Garder la mienne" }).click();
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

  // « Essayer » attend le moteur, puis montre une synthèse d'essai dont les sources ne s'ouvrent pas.
  const essayer = fenetre(page).getByRole("button", { name: "Essayer" });
  await expect(essayer).toBeEnabled();
  await essayer.click();
  const essai = fenetre(page).getByRole("article", { name: "Revue de code et retour d’expérience" });
  await expect(essai).toBeVisible();
  await expect(fenetre(page)).toContainText("Synthèse d’essai, non enregistrée");
  await expect(essai.getByRole("listitem")).toHaveCount(2);
  await expect(essai.getByRole("button")).toHaveCount(0);
  await expect(essai.getByRole("link")).toHaveCount(0);
  expect(await sansNom(fenetre(page))).toEqual([]);
  await avancer(page);

  // 6. Le rythme, puis « Activer » : la fenêtre se ferme sur la vue « Synthèse ».
  await expect(etape(page, "Le rythme")).toBeFocused();
  await expect(fenetre(page).getByRole("radio", { name: /^À la demande/ })).toBeChecked();
  await fenetre(page).getByRole("radio", { name: "Une fois par jour" }).check();
  await expect(fenetre(page).getByLabel("Heure de la synthèse")).toHaveValue("08:00");
  await fenetre(page).getByLabel("Heure de la synthèse").fill("07:30");
  expect(await sansNom(fenetre(page))).toEqual([]);
  await fenetre(page).getByRole("button", { name: "Activer" }).click();
  await expect(fenetre(page)).toBeHidden();
  await expect(page.getByRole("main", { name: "Synthèse" })).toBeVisible();
  await expect(ligne(page)).toBeVisible();
  await expect(page.getByRole("status").filter({ hasText: "Synthèse activée." })).toBeAttached();

  // L'entrée du menu ouvre maintenant les réglages, avec ce qui vient d'être saisi, sans la clé.
  await rouvrir(page);
  await expect(fenetre(page).getByRole("heading", { name: "Réglages de la Synthèse" })).toBeVisible();
  await expect(fenetre(page).getByLabel("Adresse du service")).toHaveValue(ADRESSE);
  await expect(fenetre(page).getByLabel("Clé du service")).toHaveValue("");
  await expect(fenetre(page).getByLabel("Clé du service")).not.toHaveAttribute("required");
  await expect(fenetre(page).getByRole("textbox", { name: "Modèle" })).toHaveValue("modele-rapide");
  await expect(fenetre(page).getByLabel("Consigne")).toHaveValue(assemblee);
  await expect(fenetre(page).getByLabel("Heure de la synthèse")).toHaveValue("07:30");
});

test("« Essayer » sans rien à signaler dans les canaux choisis", async ({ page, depart }) => {
  await ouvrir(page, depart, "synthese-assistant");
  await consentir(page);
  await saisirLeService(page);
  await telecharger(page);
  await avancer(page);
  await fenetre(page).getByRole("button", { name: "Tout décocher" }).click();
  await fenetre(page).getByRole("checkbox", { name: "#général" }).check();
  await avancer(page);
  await avancer(page);
  await expect(etape(page, "La consigne")).toBeFocused();
  const essayer = fenetre(page).getByRole("button", { name: "Essayer" });
  await expect(essayer).toBeEnabled();
  await essayer.click();
  await expect(fenetre(page).getByRole("status").filter({ hasText: "Rien à signaler sur les dernières 24 heures." })).toBeVisible();
  await expect(fenetre(page).getByRole("article")).toHaveCount(0);
});

test("« Essayer » dit pourquoi il attend, tant que le moteur de synthèse n'est pas téléchargé", async ({ page, depart }) => {
  await ouvrir(page, depart, "synthese-assistant");
  await consentir(page);
  await saisirLeService(page);
  await avancer(page);
  await avancer(page);
  await avancer(page);
  await expect(etape(page, "La consigne")).toBeFocused();
  const essayer = fenetre(page).getByRole("button", { name: "Essayer" });
  await expect(essayer).toBeDisabled();
  await expect(essayer).toHaveAccessibleDescription(/attend le moteur de synthèse, qui n’est pas encore téléchargé/);
  // « Activer » l'attend aussi, et le dit.
  await avancer(page);
  const activer = fenetre(page).getByRole("button", { name: "Activer" });
  await expect(activer).toBeDisabled();
  await expect(activer).toHaveAccessibleDescription(/Le moteur de synthèse n’est pas encore téléchargé/);
});

test("le service refuse la vérification : l'erreur est dite, le modèle se saisit à la main", async ({ page, depart }) => {
  await ouvrir(page, depart, "synthese-assistant", "refus-synthese-service");
  await consentir(page);
  await fenetre(page).getByLabel("Adresse du service").fill(ADRESSE);
  await fenetre(page).getByLabel("Clé du service").fill(CLE);
  await fenetre(page).getByRole("button", { name: "Vérifier" }).click();
  await expect(erreur(page)).toHaveText(/^La vérification du service a échoué\s: le service a refusé la clé \(401\)\.$/);
  // L'erreur est reliée aux deux champs qu'elle concerne.
  await expect(fenetre(page).getByLabel("Adresse du service")).toHaveAccessibleDescription(/le service a refusé la clé/);
  await expect(fenetre(page).getByLabel("Clé du service")).toHaveAccessibleDescription(/le service a refusé la clé/);
  await expect(fenetre(page).getByRole("combobox", { name: "Modèle" })).toHaveCount(0);
  await fenetre(page).getByRole("textbox", { name: "Modèle" }).fill("modele-saisi");
  await expect(suivant(page)).toBeEnabled();
});

test("le moteur refuse une adresse sans https : son message est montré tel quel", async ({ page, depart }) => {
  await ouvrir(page, depart, "synthese-assistant");
  await consentir(page);
  await fenetre(page).getByLabel("Adresse du service").fill("http://modeles.exemple.fr");
  await fenetre(page).getByLabel("Clé du service").fill(CLE);
  // La page le dit dès la saisie, sans attendre « Activer ».
  await fenetre(page).getByRole("textbox", { name: "Modèle" }).fill("modele");
  await expect(suivant(page)).toBeDisabled();
  await expect(suivant(page)).toHaveAccessibleDescription("L’adresse du service doit commencer par https://.");
  await fenetre(page).getByRole("button", { name: "Vérifier" }).click();
  await expect(erreur(page)).toHaveText(/^La vérification du service a échoué\s: l’adresse du service doit commencer par https:\/\/\.$/);
  // Une autre adresse : l'erreur de l'ancienne ne dit plus rien.
  await fenetre(page).getByLabel("Adresse du service").fill(ADRESSE);
  await expect(erreur(page)).toHaveCount(0);
});

test("le téléchargement du moteur de synthèse échoue, puis réussit", async ({ page, depart }) => {
  await ouvrir(page, depart, "synthese-assistant", "refus-synthese-moteur");
  await consentir(page);
  // L'horloge de la page arrêtée : l'avancée annoncée par le moteur se lit à chaque pas.
  await page.clock.pauseAt(new Date(Date.now() + 2000));
  await telecharger(page);
  const barre = fenetre(page).getByRole("progressbar", { name: "Téléchargement du moteur de synthèse" });
  await expect(barre).toBeVisible();
  await expect(fenetre(page).getByRole("button", { name: "Téléchargement en cours…" })).toHaveAttribute("aria-disabled", "true");
  await passer(page, 600);
  await expect(barre).toHaveAttribute("value", "50");
  await expect(fenetre(page).getByText(/^50\s%$/)).toBeVisible();
  await passer(page, 400);
  await expect(erreur(page)).toHaveText(
    /^Le téléchargement du moteur de synthèse a échoué\s: le téléchargement du moteur de synthèse a été interrompu\.$/,
  );
  await expect(barre).toHaveCount(0);
  await telecharger(page);
  await expect(erreur(page)).toHaveCount(0);
  await passer(page, 1500);
  await expect(fenetre(page)).toContainText("Le moteur de synthèse est téléchargé (version 0.0.0-demo).");
  await expect(fenetre(page).getByRole("button", { name: /^Télécharger/ })).toHaveCount(0);
  // Le bouton qui avait le focus a disparu : le focus reste dans la fenêtre, sur l'état du moteur.
  await expect(fenetre(page).getByText("Le moteur de synthèse est téléchargé")).toBeFocused();
});

test("un système sans moteur de synthèse : l'assistant le dit et ne va pas plus loin", async ({ page, depart }) => {
  await ouvrir(page, depart, "synthese-sans-moteur");
  await consentir(page);
  // Dit à sa place, avec le moteur de synthèse, et pas seulement près de « Suivant ».
  await expect(fenetre(page).locator(".note")).toHaveText(/^Ce système n’a pas de moteur de synthèse\s: la Synthèse ne peut pas y être activée\.$/);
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

test("fermer ne perd pas la saisie sans le dire, et la réouverture la retrouve sans la clé", async ({ page, depart }) => {
  await ouvrir(page, depart, "synthese-assistant");
  await consentir(page);
  await saisirLeService(page, "modele-garde");
  // La clé tapée n'est que dans la propriété de son champ : ni dans son attribut, ni dans le HTML de la page.
  await expect(fenetre(page).getByLabel("Clé du service")).toHaveValue(CLE);
  expect(await page.content()).not.toContain("cle-de-demonstration");
  await avancer(page);
  await expect(etape(page, "Les canaux")).toBeFocused();
  await fenetre(page).getByRole("checkbox", { name: "#général" }).uncheck();

  // Échap : la clé serait perdue, la fenêtre le dit et reste.
  await page.keyboard.press("Escape");
  const question = fenetre(page).getByText(
    "La clé saisie sera oubliée à la fermeture. Vos autres réponses sont gardées jusqu’à ce que vous quittiez Alpaga ou vous déconnectiez.",
  );
  await expect(question).toBeVisible();
  await expect(fenetre(page).getByRole("button", { name: "Continuer la saisie" })).toBeFocused();
  // Échap encore : on reste, et le focus revient où il était.
  await page.keyboard.press("Escape");
  await expect(question).toBeHidden();
  await expect(fenetre(page)).toBeVisible();
  await expect(fenetre(page).getByRole("checkbox", { name: "#général" })).toBeFocused();
  // Un clic sur le fond pose la même question.
  await page.locator(".overlay").click({ position: { x: 5, y: 5 } });
  await expect(question).toBeVisible();
  await fenetre(page).getByRole("button", { name: "Fermer", exact: true }).click();
  await expect(fenetre(page)).toBeHidden();

  // La clé n'est rangée nulle part dans la page.
  const garde = await page.evaluate(() => JSON.stringify([{ ...localStorage }, { ...sessionStorage }]));
  expect(garde).not.toContain("cle-de-demonstration");
  expect(await page.content()).not.toContain("cle-de-demonstration");

  // Réouverture : la même étape, la même saisie, et le champ de la clé vide.
  await rouvrir(page);
  await expect(etape(page, "Les canaux")).toBeFocused();
  await expect(fenetre(page).getByRole("checkbox", { name: "#général" })).not.toBeChecked();
  await fenetre(page).getByRole("button", { name: "Précédent" }).click();
  await expect(etape(page, "Le service")).toBeFocused();
  await expect(fenetre(page).getByLabel("Adresse du service")).toHaveValue(ADRESSE);
  await expect(fenetre(page).getByRole("textbox", { name: "Modèle" })).toHaveValue("modele-garde");
  await expect(fenetre(page).getByLabel("Clé du service")).toHaveValue("");
  await expect(suivant(page)).toBeDisabled();
  // Sans clé saisie, rien ne serait perdu : Échap ferme aussitôt.
  await page.keyboard.press("Escape");
  await expect(fenetre(page)).toBeHidden();
});

test.describe("réglages, la Synthèse activée", () => {
  const reglages = (page: Page) => page.getByRole("main", { name: "Synthèse" }).getByRole("button", { name: "Réglages" });

  /** Ouvre la vue « Synthèse », puis ses réglages par le bouton de son en-tête. */
  async function ouvrirLesReglages(page: Page, depart: string, ...drapeaux: string[]) {
    await ouvrirDemo(page, avec(depart, "synthese", ...drapeaux));
    await ligne(page).click();
    await reglages(page).click();
    await expect(fenetre(page).getByRole("heading", { name: "Réglages de la Synthèse" })).toBeVisible();
  }

  test("les réglages s'ouvrent depuis la vue, s'enregistrent et se retrouvent", async ({ page, depart }) => {
    await ouvrirLesReglages(page, depart);
    await expect(fenetre(page).getByLabel("Adresse du service")).toHaveValue("https://modeles.exemple.fr/v1");
    await expect(fenetre(page).getByRole("textbox", { name: "Modèle" })).toHaveValue("modele-de-demonstration");
    await expect(fenetre(page).getByRole("checkbox", { name: "#annonces" })).toBeChecked();
    await expect(fenetre(page).getByRole("checkbox", { name: "#support-utilisateurs" })).not.toBeChecked();
    await expect(fenetre(page).getByLabel("Consigne")).toHaveValue(/^Signale ce qui me demande une action/);
    await expect(fenetre(page).getByRole("radio", { name: "Toutes les 2 heures" })).toBeChecked();
    // Aucune option de bannière, et la clé rangée ne revient pas dans la page.
    await expect(fenetre(page).getByText(/bannière/i)).toHaveCount(0);
    await expect(fenetre(page).getByLabel("Clé du service")).toHaveValue("");
    await expect(fenetre(page).getByLabel("Clé du service")).toHaveAccessibleDescription(/Laissez vide pour garder la clé rangée/);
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

  test("une autre adresse exige de nouveau la clé", async ({ page, depart }) => {
    await ouvrirLesReglages(page, depart);
    const enregistrer = fenetre(page).getByRole("button", { name: "Enregistrer" });
    await expect(enregistrer).toBeEnabled();
    await fenetre(page).getByLabel("Adresse du service").fill("https://modeles.exemple.fr/v2");
    await expect(fenetre(page).getByLabel("Clé du service")).toHaveAttribute("required", "");
    await expect(enregistrer).toBeDisabled();
    await expect(enregistrer).toHaveAccessibleDescription("Saisissez la clé du service.");
    // « Vérifier » sans clé ne part pas vers le service.
    await fenetre(page).getByRole("button", { name: "Vérifier" }).click();
    await expect(erreur(page)).toHaveText(/la clé du service est à saisir pour cette adresse\.$/);
    await fenetre(page).getByLabel("Clé du service").fill(CLE);
    await enregistrer.click();
    await expect(fenetre(page)).toBeHidden();
    await reglages(page).click();
    await expect(fenetre(page).getByLabel("Adresse du service")).toHaveValue("https://modeles.exemple.fr/v2");
    await expect(fenetre(page).getByLabel("Clé du service")).toHaveValue("");
    await expect(fenetre(page).getByRole("button", { name: "Enregistrer" })).toBeEnabled();
  });

  test("« Essayer » montre une synthèse d'essai avec la clé rangée", async ({ page, depart }) => {
    await ouvrirLesReglages(page, depart);
    await fenetre(page).getByRole("button", { name: "Essayer" }).click();
    await expect(fenetre(page).getByRole("article", { name: "Revue de code et retour d’expérience" })).toBeVisible();
    // Rien n'est enregistré : la vue garde ses trois synthèses.
    await page.keyboard.press("Escape");
    await expect(fenetre(page)).toBeHidden();
    await expect(page.getByRole("main", { name: "Synthèse" }).getByRole("article")).toHaveCount(3);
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

// ------------------------------------------------------------------ la clé et son adresse

test("la clé tapée pour une adresse ne reste pas sous une autre, dans l'assistant", async ({ page, depart }) => {
  await ouvrir(page, depart, "synthese-assistant");
  await consentir(page);
  await saisirLeService(page);
  await expect(suivant(page)).toBeEnabled();
  // La clé d'abord, l'adresse ensuite : la clé est effacée, et la page la redemande.
  await fenetre(page).getByLabel("Adresse du service").fill("https://autre-service.exemple.fr");
  await expect(fenetre(page).getByLabel("Clé du service")).toHaveValue("");
  await expect(suivant(page)).toBeDisabled();
  await expect(suivant(page)).toHaveAccessibleDescription("Saisissez la clé du service.");
  // « Vérifier » ne part pas sans elle.
  await fenetre(page).getByRole("button", { name: "Vérifier" }).click();
  await expect(erreur(page)).toHaveText(/la clé du service est à saisir pour cette adresse\.$/);
});

test("l'assistant rouvert plus loin que le service : « Essayer » et « Activer » demandent la clé, et disent où", async ({ page, depart }) => {
  await ouvrir(page, depart, "synthese-assistant");
  await consentir(page);
  await saisirLeService(page);
  await telecharger(page);
  await avancer(page);
  await avancer(page);
  await avancer(page);
  await expect(etape(page, "La consigne")).toBeFocused();
  await page.keyboard.press("Escape");
  await fenetre(page).getByRole("button", { name: "Fermer", exact: true }).click();
  await rouvrir(page);
  await expect(etape(page, "La consigne")).toBeFocused();
  const essayer = fenetre(page).getByRole("button", { name: "Essayer" });
  await expect(fenetre(page).getByText("Saisissez la clé du service, à l’étape 2.").first()).toBeVisible();
  await expect(essayer).toBeDisabled();
  await expect(essayer).toHaveAccessibleDescription("Saisissez la clé du service, à l’étape 2.");
  await avancer(page);
  const activer = fenetre(page).getByRole("button", { name: "Activer" });
  await expect(activer).toBeDisabled();
  await expect(activer).toHaveAccessibleDescription("Saisissez la clé du service, à l’étape 2.");
});

// ------------------------------------------------------------------ un essai ne vaut que pour sa saisie

test("la synthèse d'essai s'efface quand les canaux changent, ou la consigne", async ({ page, depart }) => {
  await ouvrir(page, depart, "synthese-assistant");
  await consentir(page);
  await saisirLeService(page);
  await telecharger(page);
  await avancer(page);
  await avancer(page);
  await avancer(page);
  const essayer = fenetre(page).getByRole("button", { name: "Essayer" });
  await expect(essayer).toBeEnabled();
  await essayer.click();
  await expect(fenetre(page).getByRole("article")).toHaveCount(1);
  // Changer d'étape ne l'efface pas ; changer les canaux, si.
  await fenetre(page).getByRole("button", { name: "Précédent" }).click();
  await avancer(page);
  await expect(fenetre(page).getByRole("article")).toHaveCount(1);
  await fenetre(page).getByRole("button", { name: "Précédent" }).click();
  await fenetre(page).getByRole("button", { name: "Précédent" }).click();
  await fenetre(page).getByRole("checkbox", { name: "#général" }).uncheck();
  await avancer(page);
  await avancer(page);
  await expect(etape(page, "La consigne")).toBeFocused();
  await expect(fenetre(page).getByRole("article")).toHaveCount(0);
  // La consigne retouchée après un nouvel essai : il s'efface aussi.
  await essayer.click();
  await expect(fenetre(page).getByRole("article")).toHaveCount(1);
  await fenetre(page).getByLabel("Consigne").fill("Ne retiens que les incidents.");
  await expect(fenetre(page).getByRole("article")).toHaveCount(0);
});

test("la consigne changée pendant l'essai : sa réponse n'est pas montrée, et « Essayer » redevient possible", async ({ page, depart }) => {
  await ouvrir(page, depart, "synthese-assistant");
  await consentir(page);
  await saisirLeService(page);
  await telecharger(page);
  await avancer(page);
  await avancer(page);
  await avancer(page);
  const essayer = fenetre(page).getByRole("button", { name: "Essayer" });
  await expect(essayer).toBeEnabled();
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

// ------------------------------------------------------------------ fermer pendant que le moteur travaille

test("fermer pendant « Activer » : pas de fausse question, et l'activation est dite", async ({ page, depart }) => {
  await ouvrir(page, depart, "synthese-assistant");
  await jusquAuRythme(page);
  const activer = fenetre(page).getByRole("button", { name: "Activer" });
  await expect(activer).toBeEnabled();
  await page.clock.pauseAt(new Date(Date.now() + 2000));
  await activer.click();
  await expect(activer).toHaveAttribute("aria-busy", "true");
  // Tout est parti au moteur : Échap ferme, sans dire que la clé sera oubliée.
  await page.keyboard.press("Escape");
  await expect(fenetre(page)).toBeHidden();
  await passer(page, 1000);
  await expect(page.locator(".toast")).toHaveText("Synthèse activée.");
  await expect(ligne(page)).toBeVisible();
});

test("les raccourcis globaux ne remplacent pas l'assistant, clé saisie, sans poser la question", async ({ page, depart }) => {
  await ouvrir(page, depart, "synthese-assistant");
  await consentir(page);
  await saisirLeService(page);
  const question = fenetre(page).getByText("La clé saisie sera oubliée à la fermeture.");
  for (const touche of ["ControlOrMeta+k", "ControlOrMeta+f", "ControlOrMeta+/", "ControlOrMeta+,"]) {
    await fenetre(page).getByLabel("Adresse du service").focus();
    await page.keyboard.press(touche);
    await expect(question, touche).toBeVisible();
    await expect(page.getByRole("dialog")).toHaveCount(1);
    await fenetre(page).getByRole("button", { name: "Continuer la saisie" }).click();
    await expect(question).toBeHidden();
    await expect(fenetre(page).getByLabel("Clé du service")).toHaveValue(CLE);
  }
  // Le pied « Fermer » pose la même question, et rend le focus à son bouton si l'agent reste.
  const fermer = fenetre(page).getByRole("button", { name: "Fermer", exact: true });
  await fermer.focus();
  await page.keyboard.press("Enter");
  await expect(question).toBeVisible();
  await fenetre(page).getByRole("button", { name: "Continuer la saisie" }).click();
  await expect(fermer).toBeFocused();
  // « Fermer » : la fenêtre se ferme, sans message de plus ; l'agent refait alors son geste.
  await page.keyboard.press("ControlOrMeta+k");
  await expect(question).toBeVisible();
  await fenetre(page).getByRole("button", { name: "Fermer", exact: true }).click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(page.locator(".toast")).toHaveCount(0);
  await page.keyboard.press("ControlOrMeta+k");
  await expect(page.getByRole("dialog", { name: "Aller à ou rechercher" })).toBeVisible();
  await page.keyboard.press("Escape");
  // Sans clé saisie, rien à perdre : le raccourci ouvre sa cible, comme devant toute fenêtre.
  await rouvrir(page);
  await expect(fenetre(page).getByLabel("Clé du service")).toHaveValue("");
  await page.keyboard.press("ControlOrMeta+k");
  await expect(fenetre(page)).toBeHidden();
  await expect(page.getByRole("dialog", { name: "Aller à ou rechercher" })).toBeVisible();
  await expect(page.locator(".toast")).toHaveCount(0);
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
    await page.keyboard.press("Escape");
    await expect(fenetre(page).getByRole("button", { name: "Continuer la saisie" })).toBeVisible();
    expect(await sortis(page)).toEqual([]);
    await fenetre(page).getByRole("button", { name: "Continuer la saisie" }).click();
    await avancer(page);
    await avancer(page);
    await avancer(page);
    await expect(fenetre(page).getByRole("button", { name: "Reconstruire depuis mes réponses" })).toBeVisible();
    expect(await sortis(page)).toEqual([]);
  });

  test("les boutons des réglages restent à l'écran", async ({ page, depart }) => {
    await ouvrirDemo(page, avec(depart, "synthese"));
    await page.evaluate(() => document.querySelector<HTMLElement>('button[aria-label="Mon compte"], button[title="Mon compte"]')?.click());
    await page.getByRole("menuitem", { name: "Synthèse…", exact: true }).click();
    await expect(fenetre(page).getByRole("button", { name: "Désactiver et effacer…" })).toBeVisible();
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

test.describe("réglages : la clé, l'essai, la fermeture, les canaux quittés", () => {
  const reglages = (page: Page) => page.getByRole("main", { name: "Synthèse" }).getByRole("button", { name: "Réglages" });
  const B = "https://autre-service.exemple.fr/v1";

  async function ouvrirLesReglages(page: Page, depart: string, ...drapeaux: string[]) {
    await ouvrirDemo(page, avec(depart, "synthese", ...drapeaux));
    await ligne(page).click();
    await reglages(page).click();
    await expect(fenetre(page).getByRole("heading", { name: "Réglages de la Synthèse" })).toBeVisible();
  }

  test("la clé tapée pour une adresse ne reste pas sous une autre : la clé puis l'adresse, et A → B → A", async ({ page, depart }) => {
    await ouvrirLesReglages(page, depart);
    const adresse = fenetre(page).getByLabel("Adresse du service");
    const cle = fenetre(page).getByLabel("Clé du service");
    const enregistrer = fenetre(page).getByRole("button", { name: "Enregistrer" });
    // La clé d'abord, l'adresse ensuite.
    await cle.fill(CLE);
    await adresse.fill(B);
    await expect(cle).toHaveValue("");
    await expect(enregistrer).toBeDisabled();
    await expect(enregistrer).toHaveAccessibleDescription("Saisissez la clé du service.");
    await expect(fenetre(page).getByRole("button", { name: "Essayer" })).toBeDisabled();
    await expect(cle).toHaveAccessibleDescription(/La clé que vous aviez tapée a été effacée, l’adresse ayant changé\s: retapez-la\./);
    // A → B avec la clé de B, puis retour à A : le champ est vide, et la clé rangée pour A ne
    // remplace pas en silence celle que l'agent avait tapée. Elle est à retaper.
    await cle.fill("cle-de-b-1023");
    await adresse.fill("https://modeles.exemple.fr/v1");
    await expect(cle).toHaveValue("");
    await expect(cle).toHaveAccessibleDescription(/La clé que vous aviez tapée a été effacée/);
    await expect(enregistrer).toBeDisabled();
    await expect(fenetre(page).getByRole("button", { name: "Essayer" })).toBeDisabled();
    await fenetre(page).getByRole("button", { name: "Vérifier" }).click();
    await expect(erreur(page)).toHaveText(/la clé du service est à saisir pour cette adresse\.$/);
    await cle.fill(CLE);
    await expect(enregistrer).toBeEnabled();
    // La même adresse écrite autrement n'en est pas une autre : la clé tapée reste dans son champ.
    await adresse.fill("https://modeles.exemple.fr/v1/");
    await expect(cle).toHaveValue(CLE);
    await adresse.fill("https://Modeles.Exemple.FR:443/v1");
    await expect(cle).toHaveValue(CLE);
    await expect(enregistrer).toBeEnabled();
    await enregistrer.click();
    await expect(fenetre(page)).toBeHidden();
    await reglages(page).click();
    await expect(adresse).toHaveValue("https://modeles.exemple.fr/v1");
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
    await fenetre(page).getByLabel("Clé du service").fill(CLE);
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

  test("la garde de fermeture, par chacune de ses entrées : la clé seule et Échap, « Annuler », le fond, la croix", async ({ page, depart }) => {
    await ouvrirLesReglages(page, depart);
    const question = fenetre(page).getByText("Vos changements ne sont pas enregistrés");
    const rester = fenetre(page).getByRole("button", { name: "Continuer la saisie" });
    // Seule une clé tapée : elle serait perdue aussi.
    await fenetre(page).getByLabel("Clé du service").fill(CLE);
    await page.keyboard.press("Escape");
    await expect(question).toBeVisible();
    await rester.click();
    const annuler = fenetre(page).getByRole("button", { name: "Annuler" });
    await annuler.focus();
    await page.keyboard.press("Enter");
    await expect(question).toBeVisible();
    await rester.click();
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
    await effacer.focus();
    await page.keyboard.press("Enter");
    await fenetre(page).getByRole("button", { name: "Annuler" }).click();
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
    await expect(fenetre(page).getByRole("status").filter({ hasText: "7 canaux cochés" })).toBeVisible();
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

  test("le moteur de synthèse à télécharger de nouveau : à la fin, le focus va à son état, pas en haut de la fenêtre", async ({ page, depart }) => {
    await ouvrirLesReglages(page, depart, "synthese-moteur-absent");
    const telechargement = fenetre(page).getByRole("button", { name: "Télécharger le moteur de synthèse (96 Mo)" });
    await telechargement.focus();
    await page.keyboard.press("Enter");
    const etat = fenetre(page).getByText("Le moteur de synthèse est téléchargé");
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

const PARTIE = /L’assistant de la Synthèse s’est fermé\s: la clé tapée n’a pas été gardée, vos autres réponses le sont\.$/;

test("la question « Envoyer ce fichier quand même ? », arrivée pendant l'assistant, le remplace comme toute fenêtre : c'est dit, et le texte part", async ({ page, depart }) => {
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
  // Pendant l'envoi, l'agent ouvre l'assistant et tape sa clé.
  await rouvrir(page);
  await consentir(page);
  await saisirLeService(page);
  // L'envoi du PDF finit : la photo brute attend l'accord de l'agent, et sa question est devant lui.
  await passer(page, 1500);
  await expect(question).toBeVisible();
  await expect(fenetre(page)).toHaveCount(0);
  await expect(page.locator(".toast")).toHaveText(PARTIE);
  await question.getByRole("button", { name: "Envoyer quand même" }).focus();
  await page.keyboard.press("Enter");
  await passer(page, 2000);
  await expect(page.getByRole("main").locator(".msg", { hasText: TEXTE })).toHaveCount(1);
  // Ce que le message promet : l'assistant rouvert retrouve les réponses, sans la clé.
  await page.clock.resume();
  await rouvrir(page);
  await expect(etape(page, "Le service")).toBeFocused();
  await expect(fenetre(page).getByLabel("Adresse du service")).toHaveValue(ADRESSE);
  await expect(fenetre(page).getByLabel("Clé du service")).toHaveValue("");
});

test("une conversation qui s'ouvre pendant l'assistant le ferme, comme toute fenêtre, et c'est dit", async ({ page, depart }) => {
  await ouvrirDemo(page, avec(depart, "synthese-assistant"));
  await page.getByRole("navigation", { name: "Canaux" }).getByRole("button", { name: "Nouveau message", exact: true }).click();
  const nouveau = page.getByRole("dialog", { name: "Nouveau message" });
  await nouveau.getByRole("searchbox", { name: "Nom ou adresse e-mail" }).fill("camille");
  await nouveau.locator(".browse-row").filter({ hasText: "Camille Roux" }).getByRole("button", { name: "Écrire" }).click();
  const premier = page.getByRole("textbox", { name: "Message à Camille Roux" });
  await premier.fill("Bonjour Camille");
  await page.clock.pauseAt(new Date(Date.now() + 2000));
  await premier.press("Enter");
  // Pendant que la conversation se crée, l'agent ouvre l'assistant et commence sa clé.
  await rouvrir(page);
  await consentir(page);
  await fenetre(page).getByLabel("Adresse du service").fill(ADRESSE);
  await fenetre(page).getByLabel("Clé du service").click();
  await page.keyboard.type("CLE-SECRETE-");
  await passer(page, 1000);
  // La conversation créée s'ouvre : l'assistant n'est plus à l'écran, et un message le dit.
  await expect(fenetre(page)).toHaveCount(0);
  await expect(page.locator(".toast")).toHaveText(PARTIE);
  // La clé tapée n'est gardée nulle part dans la page.
  await expect(page.getByRole("main").locator(".msg", { hasText: "CLE-SECRETE" })).toHaveCount(0);
  await expect(page.getByRole("main").getByRole("textbox").first()).not.toHaveValue(/CLE-SECRETE/);
  expect(await page.content()).not.toContain("CLE-SECRETE-");
});

test("une question de fermeture tombée d'elle-même ne revient pas : la clé retapée arrive entière dans son champ", async ({ page, depart }) => {
  await ouvrir(page, depart, "synthese-assistant");
  await consentir(page);
  await saisirLeService(page);
  await page.keyboard.press("Escape");
  const question = fenetre(page).getByText("La clé saisie sera oubliée à la fermeture.");
  await expect(question).toBeVisible();
  // L'adresse change : la clé s'efface, il n'y a plus rien à perdre, la question tombe.
  await fenetre(page).getByLabel("Adresse du service").fill("https://autre-service.exemple.fr");
  await expect(question).toHaveCount(0);
  await fenetre(page).getByLabel("Clé du service").click();
  await page.keyboard.type("ABCDEF");
  await expect(fenetre(page).getByLabel("Clé du service")).toHaveValue("ABCDEF");
  await expect(question).toHaveCount(0);
});

test("la question tombée d'elle-même pendant la frappe de l'adresse : la frappe reste dans l'adresse, touche après touche", async ({ page, depart }) => {
  await ouvrir(page, depart, "synthese-assistant");
  await consentir(page);
  await fenetre(page).getByLabel("Adresse du service").fill(`${ADRESSE}/v1`);
  await fenetre(page).getByRole("textbox", { name: "Modèle" }).fill("modele-de-demonstration");
  const cle = fenetre(page).getByLabel("Clé du service");
  await cle.fill(CLE);
  await page.keyboard.press("Escape");
  await expect(fenetre(page).getByText("La clé saisie sera oubliée à la fermeture.")).toBeVisible();
  // Sans répondre, l'agent corrige l'adresse au clavier : …/v1 devient …/v2, puis il la complète.
  const adresse = fenetre(page).getByLabel("Adresse du service");
  await adresse.click();
  await page.keyboard.press("End");
  await page.keyboard.press("Backspace");
  await page.keyboard.type("2/suite");
  await expect(adresse).toHaveValue(`${ADRESSE}/v2/suite`);
  await expect(adresse).toBeFocused();
  await expect(cle).toHaveValue("");
  await expect(suivant(page)).toBeDisabled();
});

test.describe("« Suivant » à la souris pendant le téléchargement du moteur de synthèse", () => {
  // Assez haut pour que l'étape du service tienne à l'écran, bouton compris.
  test.use({ viewport: { width: 1280, height: 1000 } });

  test("le bouton ne bouge pas sous le pointeur, du clic sur « Télécharger » à la fin ; un clic de souris passe à l'étape suivante", async ({ page, depart }) => {
    await ouvrir(page, depart, "synthese-assistant");
    await consentir(page);
    await saisirLeService(page);
    await page.clock.pauseAt(new Date(Date.now() + 2000));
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
    await fenetre(page).getByRole("button", { name: "Télécharger le moteur de synthèse (96 Mo)" }).click();
    await page.mouse.move(x, y);
    const places = new Set([await place()]);
    const sous = new Set([await sousLePointeur()]);
    // Chaque annonce d'avancée (25, 50, 75, 100 %), puis la fin du téléchargement.
    for (let pas = 0; pas < 17; pas++) {
      await page.clock.runFor(100);
      places.add(await place());
      sous.add(await sousLePointeur());
    }
    await expect(fenetre(page)).toContainText("Le moteur de synthèse est téléchargé");
    expect([...places]).toEqual([initiale]);
    expect([...sous]).toEqual(["Suivant"]);
    // Le clic, à la souris, là où le pointeur attendait.
    await page.mouse.down();
    await page.mouse.up();
    await expect(etape(page, "Les canaux")).toBeFocused();
  });

  test("un clic de souris sur « Suivant » pendant le téléchargement, juste après une annonce d'avancée, passe à l'étape suivante", async ({ page, depart }) => {
    await ouvrir(page, depart, "synthese-assistant");
    await consentir(page);
    await saisirLeService(page);
    await page.clock.pauseAt(new Date(Date.now() + 2000));
    const depuis = await suivant(page).boundingBox();
    await fenetre(page).getByRole("button", { name: "Télécharger le moteur de synthèse (96 Mo)" }).click();
    await page.mouse.move(depuis!.x + depuis!.width / 2, depuis!.y + depuis!.height / 2);
    for (let pas = 0; pas < 4; pas++) await page.clock.runFor(100);
    await expect(fenetre(page).getByText(/^25\s%$/)).toBeVisible();
    await page.mouse.down();
    await page.mouse.up();
    await expect(etape(page, "Les canaux")).toBeFocused();
  });
});

