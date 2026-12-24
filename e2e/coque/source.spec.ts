// Le PARC dont les produits viennent d'un service : la page montre les derniers lus, demande au moteur
// à les relire, et reçoit le résultat. Le moteur est joué ici ; ce qu'il fait vraiment est éprouvé
// dans `coque/source/essais.rs` et `parc.rs`.

import { type Page } from "@playwright/test";
import { contraste, expect, test } from "./outils";
import { DEMO, commander, champ, etat, lus, messages, moteurDe, ouvrirParc, panneau, recharger, rendre, simulerLeMicro, tuile } from "./parc-page";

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

test("avec la voix : la seconde lecture propose les produits du moment, par leur rang dans la liste reçue", async ({ page }) => {
  await simulerLeMicro(page);
  await ouvrirParc(page, { ...lus(AVANT), voix: true });
  // Décalée : le rang de Bigorneau dans la liste reçue n'est pas celui du mur.
  const recue = [...DEMO.slice(5), ...DEMO.slice(0, 5)];
  await rendre(page, lus(recue));
  await page.locator("#micro").click();
  const moteur = moteurDe(page);
  await moteur({ etat: "pret" });
  await moteur({ etat: "texte", rang: 1, texte: "Zoome sur bigornaud de mer" });
  const relire = (await messages(page)).filter((m) => m.genre === "relire");
  expect(relire).toHaveLength(1);
  // Le plus proche d'abord.
  expect(recue[Number(relire[0].contenu.split(",")[0])].nom).toBe("Bigorneau");
});

test("micro coupé par un rechargement : la page relit ses produits, et un échec ne cache pas pourquoi le micro s'est coupé", async ({ page }) => {
  await simulerLeMicro(page);
  await ouvrirParc(page, { ...lus(DEMO), voix: true });
  await rendre(page, lus(DEMO));
  await tuile(page, "Bigorneau").click();
  await page.locator("#micro").click();
  const moteur = moteurDe(page);
  await moteur({ etat: "pret" });
  await recharger(page);
  expect((await messages(page)).map((m) => [m.genre, m.contenu])).toEqual([["ecoute", "revenue"], ["actualiser", ""]]);
  await moteur({ etat: "coupe", raison: "trois minutes sans ordre" });
  await rendre(page, lus(DEMO, { erreur: ERREUR }));
  await expect(page.locator("#echec")).toBeInViewport({ ratio: 1 });
  await expect(etat(page)).toHaveText(/^Micro coupé\s?: trois minutes sans ordre\.$/);
  await expect(panneau(page)).toHaveAccessibleName("Bigorneau");
  // Demandé par la personne, l'échec se dit.
  await bouton(page).click();
  await rendre(page, lus(DEMO, { erreur: ERREUR }));
  await expect(etat(page)).toHaveText(`Produits non relus\u00a0: ${ERREUR}.`);
});

test("rechargée, la page retrouve ce qu'elle a reçu en dernier, avant toute réponse de la source", async ({ page }) => {
  await simulerLeMicro(page);
  // Ouverte sur le jeu inventé : rien n'avait encore été lu.
  const inventes = AVANT.map((p) => ({ ...p, nom: `Faux ${p.nom}` }));
  let fichier: object = { ...lus(inventes, { quand: null }), demonstration: "les produits de ce poste n’ont pas encore été lus", voix: true };
  await ouvrirParc(page, () => fichier);
  await expect(page.locator("#demonstration")).toBeVisible();
  // Le moteur refait le fichier, puis le dit à la page (`source::refresh`).
  fichier = { ...lus(DEMO), voix: true };
  await rendre(page, fichier);
  await tuile(page, "Bigorneau").click();
  await expect(panneau(page)).toHaveAccessibleName("Bigorneau");
  await page.locator("#micro").click();
  await moteurDe(page)({ etat: "pret" });
  await recharger(page);
  await expect(page.locator("#demonstration")).toBeHidden();
  await expect(panneau(page)).toHaveAccessibleName("Bigorneau");
  await expect(page.locator("#mur .tuile")).toHaveCount(DEMO.length);
});
