// Le PARC dont les produits viennent d'un service : la page montre les derniers lus, demande au moteur
// à les relire, et reçoit le résultat. Le moteur est joué ici ; ce qu'il fait vraiment est éprouvé
// dans `coque/source/essais.rs` et `parc.rs`.

import { type Page } from "@playwright/test";
import { contraste, expect, test } from "./outils";
import { DEMO, commander, champ, devant, etat, lus, messages, ouvrirParc, panneau, rendre, tuile } from "./parc-page";

const MOT = { genre: "actualiser", rang: 0, contenu: "" };
const ERREUR = "le serveur est injoignable. Vérifiez votre connexion, puis réessayez";
const bouton = (page: Page) => page.getByRole("button", { name: /^(Actualiser|Lecture…)$/ });
const AVANT = DEMO.slice(0, 12);

test("à l'ouverture : les derniers produits lus et leur date, puis la relecture, sans un mot", async ({ page }) => {
  const { ailleurs, erreurs } = await ouvrirParc(page, lus(AVANT, { ignorees: 2 }));
  await expect(page.locator("#mur .tuile")).toHaveCount(12);
  await expect(page.locator("#source")).toHaveText(/^Table inventée · lu le 5 janvier 2026 à \d\d:30 · 2 lignes non reprises$/);
  // Un seul mot, vide : la page ne dit ni quoi, ni où.
  expect(await messages(page)).toEqual([MOT]);
  await expect(bouton(page)).toHaveText("Lecture…");
  await expect(bouton(page)).toHaveAttribute("aria-disabled", "true");
  const avant = await etat(page).textContent();
  await rendre(page, lus(DEMO));
  await expect(page.locator("#mur .tuile")).toHaveCount(32);
  await expect(page.locator("#accueil")).toHaveText("32 produits");
  await expect(bouton(page)).toHaveText("Actualiser");
  // Personne ne l'a demandé : l'état ne change pas, rien n'est lu à voix haute.
  await expect(etat(page)).toHaveText(avant!);
  await expect(page.locator("#echec")).toBeHidden();
  await expect(page.locator("#demonstration")).toBeHidden();
  expect([ailleurs, erreurs]).toEqual([[], []]);
});

test("« Actualiser » au clavier : une demande à la fois, le focus reste, le résultat est dit", async ({ page }) => {
  await ouvrirParc(page, lus(AVANT));
  await rendre(page, lus(AVANT));
  await bouton(page).focus();
  await page.keyboard.press("Enter");
  await expect(etat(page)).toHaveText("Lecture des produits…");
  await page.keyboard.press("Enter");
  await page.keyboard.press("Space");
  expect(await messages(page)).toEqual([MOT, MOT]);
  await expect(bouton(page)).toBeFocused();
  await rendre(page, lus(DEMO));
  await expect(bouton(page)).toBeFocused();
  await expect(etat(page)).toHaveText("Produits à jour\u00a0: 32 produits.");
  // Les commandes connaissent les nouveaux produits.
  await commander(page, DEMO.at(-1)!.nom);
  await expect(panneau(page)).toHaveAccessibleName(DEMO.at(-1)!.nom);
});

test("un échec : les produits et leur date restent, la raison se lit et se dit ; il s'efface ensuite", async ({ page }) => {
  await ouvrirParc(page, lus(AVANT));
  const source = await page.locator("#source").textContent();
  await rendre(page, lus(AVANT, { erreur: ERREUR }));
  const bandeau = page.locator("#echec");
  await expect(bandeau).toBeInViewport({ ratio: 1 });
  await expect(bandeau).toHaveText(`Produits non relus\u00a0: ${ERREUR}.`);
  expect(await contraste(bandeau)).toBeGreaterThanOrEqual(4.5);
  await expect(etat(page)).toHaveText(`Produits non relus\u00a0: ${ERREUR}.`);
  await expect(page.locator("#mur .tuile")).toHaveCount(12);
  await expect(page.locator("#source")).toHaveText(source!);
  await expect(page.locator("#demonstration")).toBeHidden();
  await bouton(page).click();
  await rendre(page, lus(AVANT));
  await expect(bandeau).toBeHidden();
  await expect(etat(page)).toHaveText("Produits à jour\u00a0: 12 produits.");
});

test("rien n'a encore été lu : le jeu inventé garde son bandeau, jusqu'aux vrais produits", async ({ page }) => {
  const raison = "les produits de ce poste n’ont pas encore été lus";
  const invente = { ...lus(DEMO, { quand: null }), demonstration: raison };
  await ouvrirParc(page, invente);
  await expect(page.locator("#demonstration")).toHaveText(`Données de démonstration\u00a0: ${raison}.`);
  await rendre(page, { ...invente, lecture: { quand: null, ignorees: 0, erreur: ERREUR } });
  await expect(page.locator("#demonstration")).toBeInViewport({ ratio: 1 });
  await expect(page.locator("#echec")).toBeInViewport({ ratio: 1 });
  const vrais = [{ nom: "Barque", departement: "Rade", phase: 1, audience: 2 }];
  await rendre(page, lus(vrais));
  // Tous les inventés sont partis, avec leur bandeau.
  await expect(page.locator("#mur .tuile")).toHaveCount(1);
  await expect(page.locator("#departements button")).toHaveCount(1);
  await expect(page.locator("#demonstration")).toBeHidden();
  await expect(page.locator("#echec")).toBeHidden();
});

test("la relecture laisse la personne où elle est : tuile, fiche, liste, champ", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await ouvrirParc(page, lus(DEMO));
  // Un produit de plus en tête : tous les rangs changent.
  const plus = (n: number) => lus([...Array.from({ length: n }, (_, i) => ({ nom: `Neuf ${i}`, departement: "Forêt", phase: 0, audience: 0 })), ...DEMO]);
  await tuile(page, "Bigorneau").focus();
  await rendre(page, plus(1));
  await expect(tuile(page, "Bigorneau")).toBeFocused();
  await page.keyboard.press("Enter");
  await rendre(page, plus(2));
  await expect(panneau(page)).toHaveAccessibleName("Bigorneau");
  await expect(panneau(page)).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(tuile(page, "Bigorneau")).toBeFocused();
  // Une liste reçoit le produit nouveau.
  await page.locator("#departements").getByRole("button", { name: "Forêt, 10 produits" }).focus();
  await page.keyboard.press("Enter");
  await rendre(page, plus(3));
  await expect(panneau(page)).toContainText("11 produits");
  await page.keyboard.press("Escape");
  await expect(page.locator("#departements").getByRole("button", { name: "Forêt, 11 produits" })).toBeFocused();
  // Le produit ouvert par une commande : fermer sa fiche ramène au champ.
  await commander(page, "bigorneau");
  await panneau(page).focus();
  await rendre(page, plus(2));
  await page.keyboard.press("Escape");
  await expect(champ(page)).toBeFocused();
  await champ(page).fill("big");
  await rendre(page, plus(4));
  await expect(champ(page)).toBeFocused();
  await expect(champ(page)).toHaveValue("big");
});

test("la relecture garde l'arrêt de tabulation du mur, par le nom du produit", async ({ page }) => {
  await ouvrirParc(page, lus(DEMO));
  const arrets = page.locator('#mur .tuile[tabindex="0"]');
  await tuile(page, "Bigorneau").focus();
  await champ(page).focus();
  // Deux produits de plus en tête : le rang de la tuile a changé, pas l'arrêt.
  await rendre(page, lus([...["Neuf", "Autre"].map((nom) => ({ nom, departement: "Forêt", phase: 0, audience: 0 })), ...DEMO]));
  await expect(champ(page)).toBeFocused();
  await expect(arrets).toHaveCount(1);
  await expect(arrets).toHaveAccessibleName(/^Bigorneau,/);
  await page.keyboard.press("Escape");
  await expect(tuile(page, "Bigorneau")).toBeFocused();
  // Le produit n'y est plus : l'arrêt revient à la première tuile, et il n'y en a qu'un.
  await champ(page).focus();
  await rendre(page, lus(DEMO.filter((p) => p.nom !== "Bigorneau")));
  await expect(arrets).toHaveCount(1);
  await page.keyboard.press("Escape");
  await expect(page.locator("#mur .tuile").first()).toBeFocused();
});

test("un département qui n'y est plus rend le focus au mur", async ({ page }) => {
  await ouvrirParc(page, lus(DEMO));
  await page.locator("#departements").getByRole("button", { name: /^Littoral/ }).focus();
  await rendre(page, lus(DEMO.filter((p) => p.departement !== "Littoral")));
  await expect(page.locator("#mur .tuile").first()).toBeFocused();
});

test("la fiche d'un produit qui n'y est plus se ferme, et cela se dit", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await ouvrirParc(page, lus(DEMO));
  await tuile(page, "Bigorneau").click();
  await rendre(page, lus(DEMO.filter((p) => p.nom !== "Bigorneau")));
  await expect(page.locator("#voile")).toBeHidden();
  await expect(etat(page)).toHaveText("Produits à jour\u00a0: Bigorneau n’y figure plus, sa fiche est fermée.");
  expect(await page.evaluate(() => document.activeElement?.className)).toContain("tuile");
});

test("un produit qui change de département garde sa fiche ; s'il a un homonyme, on ne devine pas", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await ouvrirParc(page, lus(DEMO));
  const change = (departement: string) => DEMO.map((p) => (p.nom === "Bigorneau" ? { ...p, departement } : p));
  // Ouvert depuis la liste de son département, qu'il quitte.
  const ancien = DEMO.find((p) => p.nom === "Bigorneau")!.departement;
  await page.locator("#departements").getByRole("button", { name: new RegExp(`^${ancien},`) }).click();
  await page.keyboard.press(String(DEMO.filter((p) => p.departement === ancien).findIndex((p) => p.nom === "Bigorneau") + 1));
  await expect(panneau(page)).toHaveAccessibleName("Bigorneau");
  await rendre(page, lus(change("Verger")));
  await expect(panneau(page)).toHaveAccessibleName("Bigorneau");
  await expect(panneau(page)).toContainText("Verger");
  await expect(panneau(page)).toBeFocused();
  await expect(etat(page)).not.toContainText("n’y figure plus");
  // Deux produits portent ce nom, puis celui de la fiche part : l'autre ne prend pas sa place.
  const autre = { ...DEMO.find((p) => p.nom === "Bigorneau")!, departement: "Dune" };
  await rendre(page, lus([...change("Verger"), autre]));
  await expect(panneau(page)).toContainText("Verger");
  await rendre(page, lus([...DEMO.filter((p) => p.nom !== "Bigorneau"), autre]));
  await expect(page.locator("#voile")).toBeHidden();
  await expect(etat(page)).toHaveText("Produits à jour\u00a0: Bigorneau n’y figure plus, sa fiche est fermée.");
});

test("sans source : ni « Actualiser », ni échec, ni demande", async ({ page }) => {
  await ouvrirParc(page);
  await expect(page.locator("#actualiser")).toBeHidden();
  await expect(page.locator("#echec")).toBeHidden();
  expect(await messages(page)).toEqual([]);
});

// La relecture sans qu'on la demande : ses attentes sont éprouvées dans `src/parc/relecture.test.ts` ;
// ici, ce que la page en fait.

const MINUTE = 60_000;
/** La page ouverte, une première lecture finie, sous une horloge factice, qui n'avance qu'à la demande. */
async function ouvrirAvecHorloge(page: Page, donnees = lus(AVANT)) {
  await page.clock.install({ time: Date.UTC(2026, 0, 5, 9, 30) });
  await ouvrirParc(page, donnees);
  await page.clock.pauseAt(Date.UTC(2026, 0, 5, 9, 30, 30));
  await rendre(page, donnees);
}
const demandes = async (page: Page) => (await messages(page)).length;

test("devant, elle se relit toutes les cinq minutes, sans un mot ; jamais avant que la coque l'ait dit", async ({ page }) => {
  await ouvrirAvecHorloge(page);
  const avant = await etat(page).textContent();
  await page.clock.runFor(4 * MINUTE);
  expect(await demandes(page)).toBe(1);
  await devant(page, true);
  await page.clock.runFor(MINUTE);
  expect(await messages(page)).toEqual([MOT, MOT]);
  await rendre(page, lus(DEMO, { quand: Date.UTC(2026, 0, 5, 9, 35) }));
  await expect(page.locator("#mur .tuile")).toHaveCount(32);
  await expect(page.locator("#source")).toContainText(/à \d\d:35$/);
  await expect(etat(page)).toHaveText(avant!);
});

test("ni un autre onglet devant, ni une page cachée ne se relisent ; au retour de l'un ou de l'autre, aussitôt", async ({ page }) => {
  await ouvrirAvecHorloge(page);
  const cacher = (etatVu: "visible" | "hidden") =>
    page.evaluate((valeur) => {
      Object.defineProperty(document, "visibilityState", { configurable: true, get: () => valeur });
      document.dispatchEvent(new Event("visibilitychange"));
    }, etatVu);
  await devant(page, true);
  await devant(page, false);
  await page.clock.runFor(20 * MINUTE);
  expect(await demandes(page)).toBe(1);
  await devant(page, true);
  await page.clock.runFor(1);
  expect(await demandes(page)).toBe(2);
  await rendre(page, lus(AVANT));
  await cacher("hidden");
  await page.clock.runFor(20 * MINUTE);
  // Devant, mais cachée : il faut les deux.
  await devant(page, true);
  await page.clock.runFor(1);
  expect(await demandes(page)).toBe(2);
  await cacher("visible");
  await page.clock.runFor(1);
  expect(await demandes(page)).toBe(3);
});

test("un échec se dit une fois ; les suivants restent dans le bandeau, avec la date de la dernière réussite", async ({ page }) => {
  await ouvrirAvecHorloge(page, lus(DEMO));
  await devant(page, true);
  const source = await page.locator("#source").textContent();
  const phrase = `Produits non relus\u00a0: ${ERREUR}.`;
  await page.clock.runFor(5 * MINUTE);
  await rendre(page, lus(DEMO, { erreur: ERREUR }));
  await expect(etat(page)).toHaveText(phrase);
  // La personne a fait autre chose : le second échec n'efface pas ce qu'elle lit.
  await tuile(page, "Bigorneau").click();
  const lue = await etat(page).textContent();
  expect(lue).not.toBe(phrase);
  await page.clock.runFor(10 * MINUTE);
  expect(await demandes(page)).toBe(3);
  await rendre(page, lus(DEMO, { erreur: ERREUR }));
  await expect(etat(page)).toHaveText(lue!);
  await expect(page.locator("#echec")).toHaveText(phrase);
  await expect(page.locator("#source")).toHaveText(source!);
  await expect(panneau(page)).toHaveAccessibleName("Bigorneau");
  // Demandé, il se dit toujours ; puis l'attente repart de dix minutes.
  await bouton(page).click();
  await rendre(page, lus(DEMO, { erreur: ERREUR }));
  await expect(etat(page)).toHaveText(phrase);
  await page.clock.runFor(10 * MINUTE);
  expect(await demandes(page)).toBe(5);
});

const PERDUE = "Produits non relus\u00a0: la réponse n’est pas venue.";

test("une réponse qui ne vient pas compte comme un échec : le bouton revient, et la page reprend dix minutes après", async ({ page }) => {
  await ouvrirAvecHorloge(page);
  const source = await page.locator("#source").textContent();
  await devant(page, true);
  await page.clock.runFor(5 * MINUTE);
  expect(await demandes(page)).toBe(2);
  await page.clock.runFor(MINUTE - 1);
  await expect(bouton(page)).toHaveText("Lecture…");
  await expect(page.locator("#echec")).toBeHidden();
  await page.clock.runFor(1);
  await expect(bouton(page)).toHaveText("Actualiser");
  await expect(bouton(page)).not.toHaveAttribute("aria-disabled");
  await expect(page.locator("#echec")).toHaveText(PERDUE);
  await expect(etat(page)).toHaveText(PERDUE);
  await expect(page.locator("#mur .tuile")).toHaveCount(12);
  await expect(page.locator("#source")).toHaveText(source!);
  await page.clock.runFor(10 * MINUTE - 1);
  expect(await demandes(page)).toBe(2);
  await page.clock.runFor(1);
  expect(await demandes(page)).toBe(3);
  await rendre(page, lus(DEMO));
  await expect(page.locator("#echec")).toBeHidden();
  await expect(page.locator("#mur .tuile")).toHaveCount(32);
  // La réponse est venue : son délai ne sonne plus.
  await page.clock.runFor(2 * MINUTE);
  await expect(page.locator("#echec")).toBeHidden();
  await page.clock.runFor(3 * MINUTE);
  expect(await demandes(page)).toBe(4);
});

test("une réponse en retard est prise, et un échec en retard ne compte pas deux fois", async ({ page }) => {
  await ouvrirAvecHorloge(page);
  await devant(page, true);
  // Réussie : ses produits, plus de bandeau, et cinq minutes de nouveau.
  await page.clock.runFor(6 * MINUTE);
  await expect(page.locator("#echec")).toHaveText(PERDUE);
  await page.clock.runFor(MINUTE);
  await rendre(page, lus(DEMO));
  await expect(page.locator("#mur .tuile")).toHaveCount(32);
  await expect(page.locator("#echec")).toBeHidden();
  await page.clock.runFor(5 * MINUTE);
  expect(await demandes(page)).toBe(3);
  // Manquée : le bandeau en dit la vraie raison, sans un mot de plus, et l'attente ne bouge pas.
  await page.clock.runFor(MINUTE);
  await expect(etat(page)).toHaveText(PERDUE);
  await page.clock.runFor(MINUTE);
  await rendre(page, lus(DEMO, { erreur: ERREUR }));
  await expect(page.locator("#echec")).toHaveText(`Produits non relus\u00a0: ${ERREUR}.`);
  await expect(etat(page)).toHaveText(PERDUE);
  await page.clock.runFor(9 * MINUTE - 1);
  expect(await demandes(page)).toBe(3);
  await page.clock.runFor(1);
  expect(await demandes(page)).toBe(4);
});

test("hors champ, une réponse perdue se compte aussi : au retour, la page relit", async ({ page }) => {
  await ouvrirAvecHorloge(page);
  await devant(page, true);
  await page.clock.runFor(5 * MINUTE);
  await devant(page, false);
  await page.clock.runFor(20 * MINUTE);
  await expect(page.locator("#echec")).toHaveText(PERDUE);
  await expect(bouton(page)).toHaveText("Actualiser");
  expect(await demandes(page)).toBe(2);
  await devant(page, true);
  await page.clock.runFor(1);
  expect(await demandes(page)).toBe(3);
});

test("sans source, devant pendant une heure : aucune demande", async ({ page }) => {
  await page.clock.install();
  await ouvrirParc(page);
  await devant(page, true);
  await page.clock.runFor(60 * MINUTE);
  expect(await messages(page)).toEqual([]);
});

for (const [width, height] of [[1280, 800], [640, 480], [320, 256]] as const)
  test(`à ${width} × ${height}, « Actualiser » et l'échec s'atteignent sans défilement de côté`, async ({ page }) => {
    await page.setViewportSize({ width, height });
    await ouvrirParc(page, lus(DEMO, { erreur: ERREUR, ignorees: 3 }));
    await rendre(page, lus(DEMO, { erreur: ERREUR, ignorees: 3 }));
    expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)).toBeLessThanOrEqual(0);
    await bouton(page).scrollIntoViewIfNeeded();
    const boite = (await bouton(page).boundingBox())!;
    expect(boite.height).toBeGreaterThanOrEqual(32);
    expect(await contraste(bouton(page))).toBeGreaterThanOrEqual(4.5);
    await bouton(page).click();
    await expect(bouton(page)).toHaveText("Lecture…");
    expect(await contraste(bouton(page))).toBeGreaterThanOrEqual(4.5);
  });
