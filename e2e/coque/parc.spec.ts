// La page du PARC, dans un vrai moteur de navigateur, avec le jeu inventé. Elle est servie
// comme la coque la sert : ses fichiers, `parc.json` écrit pour elle, et la même politique de
// contenu. Le script de la coque qui rend le focus à la barre est posé avant elle.

import { type Page } from "@playwright/test";
import { contraste, expect, focus, liste, onglet, onglets, ouvrir, test } from "./outils";

import demonstration from "../../src-tauri/src/parc/demonstration.json" with { type: "json" };

const DEMO = demonstration.produits;
const DOSSIER = "src-tauri/src/parc";
const CSP =
  "default-src 'none'; script-src 'self' 'nonce-abc'; style-src 'self'; img-src 'self'; media-src 'self'; font-src 'self'; worker-src 'self'; connect-src 'self'; frame-src 'none'; object-src 'none'; base-uri 'none'; form-action 'none'";
const TYPES: Record<string, string> = { html: "text/html", css: "text/css", js: "text/javascript" };

/** Ouvre la page du PARC ; rend ce qu'elle a demandé hors d'elle, et ses erreurs. */
async function ouvrirParc(page: Page, donnees?: unknown) {
  const ailleurs: string[] = [];
  const erreurs: string[] = [];
  page.on("pageerror", (e) => erreurs.push(e.message));
  page.on("console", (m) => m.type() === "error" && erreurs.push(m.text()));
  await page.addInitScript(() => {
    Object.assign(window, { recu: [] as string[] });
    Object.assign(window, { ipc: { postMessage: (m: string) => (window as unknown as { recu: string[] }).recu.push(m) } });
  });
  await page.addInitScript({ path: "src-tauri/src/coque/page.js" });
  await page.route("**/*", async (route) => {
    const url = new URL(route.request().url());
    if (url.host !== "parc.localhost") {
      ailleurs.push(url.href);
      return route.abort();
    }
    const nom = url.pathname.slice(1) || "index.html";
    if (nom === "parc.json" && donnees) return route.fulfill({ json: donnees });
    if (nom === "parc.json") return route.fulfill({ path: `${DOSSIER}/demonstration.json`, contentType: "application/json" });
    const type = TYPES[nom.split(".").pop() ?? ""];
    if (!type || nom === "favicon.ico") return route.fulfill({ status: 404 });
    return route.fulfill({
      path: `${DOSSIER}/${nom}`,
      contentType: `${type}; charset=utf-8`,
      headers: nom === "index.html" ? { "content-security-policy": CSP } : {},
    });
  });
  await page.goto("http://parc.localhost/index.html");
  await expect(page.locator("html")).toHaveAttribute("data-pret", "oui");
  return { ailleurs, erreurs };
}

const tuile = (page: Page, nom: string) => page.locator("#mur").getByRole("button", { name: new RegExp(`^${nom},`) });
const panneau = (page: Page) => page.locator("#panneau");
const champ = (page: Page) => page.getByRole("textbox", { name: "Commande ou nom de produit" });
const etat = (page: Page) => page.getByRole("status");
const commander = async (page: Page, texte: string) => {
  await champ(page).fill(texte);
  await page.keyboard.press("Enter");
};

test("le mur : chaque tuile dit produit, département et phase ; rien n'est demandé ailleurs", async ({ page }) => {
  const { ailleurs, erreurs } = await ouvrirParc(page);
  expect(await page.locator("#mur .tuile").count()).toBe(32);
  await expect(page.locator("#accueil")).toHaveText("32 produits");
  await expect(tuile(page, "Phare")).toHaveAccessibleName(/^Phare, département Littoral, \S/);
  await expect(page.locator("#mur").getByRole("group", { name: "Rivière, 7 produits" })).toBeAttached();
  // La couleur ne dit pas seule le département : son nom est écrit en tête de ses tuiles.
  await expect(page.locator(".repere")).toHaveText(["Forêt8", "Rivière7", "Montagne6", "Littoral6", "Prairie5"]);
  await page.waitForTimeout(200);
  expect([ailleurs, erreurs]).toEqual([[], []]);
  await expect(page.locator("#demonstration")).toBeHidden();
});

test("au clavier : du mur à la fiche et retour, le focus revient à sa tuile", async ({ page, suivant }) => {
  await ouvrirParc(page);
  await tuile(page, "Clairière").focus();
  await page.keyboard.press(suivant);
  await expect(tuile(page, "Sous-bois")).toBeFocused();
  await page.keyboard.press("ArrowRight");
  await expect(tuile(page, "Lisière")).toBeFocused();
  await page.keyboard.press("ArrowDown");
  const dessous = await focus(page);
  expect(dessous).not.toMatch(/^Lisière/);
  await page.keyboard.press("ArrowUp");
  await expect(tuile(page, "Lisière")).toBeFocused();
  await page.keyboard.press("Enter");
  // La fiche reçoit le focus, avec son nom et ses faits.
  await expect(panneau(page)).toBeFocused();
  await expect(panneau(page)).toHaveAccessibleName("Lisière");
  await expect(panneau(page)).toHaveAccessibleDescription(/Département Forêt .*Cycle de vie .*Utilisateurs par an/);
  expect(await page.locator("#mur").evaluate((el) => (el as HTMLElement).inert)).toBe(true);
  await page.keyboard.press("ArrowRight");
  await expect(panneau(page)).toHaveAccessibleName("Canopée");
  await page.keyboard.press("Escape");
  await expect(tuile(page, "Lisière")).toBeFocused();
  await expect(page.locator("#voile")).toBeHidden();
});

test("un département, un numéro, une fiche : Échap remonte d'un niveau à la fois", async ({ page }) => {
  await ouvrirParc(page);
  const filtre = page.getByRole("navigation", { name: "Départements" }).getByRole("button", { name: "Rivière, 7 produits" });
  await filtre.click();
  await expect(filtre).toHaveAttribute("aria-pressed", "true");
  await expect(panneau(page)).toHaveAccessibleName("Rivière");
  await expect(panneau(page).getByRole("listitem")).toHaveCount(7);
  await page.keyboard.press("2");
  await expect(panneau(page)).toHaveAccessibleName("Méandre");
  await expect(panneau(page)).toContainText("Produit 2 sur 7");
  await page.keyboard.press("Escape");
  await expect(panneau(page)).toHaveAccessibleName("Rivière");
  await page.keyboard.press("Escape");
  await expect(page.locator("#voile")).toBeHidden();
});

test("le champ de commande garde le focus, et l'état dit le résultat", async ({ page }) => {
  await ouvrirParc(page);
  await page.keyboard.press("/");
  await expect(champ(page)).toBeFocused();
  await commander(page, "zoome sur le phare");
  await expect(panneau(page)).toHaveAccessibleName("Phare");
  await expect(etat(page)).toHaveText(/^Fiche ouverte\s?: Phare, département Littoral/);
  await expect(champ(page)).toBeFocused();
  // La commande suivante s'écrit sans rien chercher.
  await page.keyboard.type("dézoome");
  await page.keyboard.press("Enter");
  await expect(page.locator("#voile")).toBeHidden();
  await commander(page, "écorce");
  await expect(panneau(page)).toHaveAccessibleName(/Quel produit ouvrir/);
  await commander(page, "la deuxième");
  await expect(panneau(page)).toHaveAccessibleName("Écorce v3");
  await commander(page, "quelque chose d’autre");
  await expect(etat(page)).toHaveText(/^Aucun résultat/);
  await commander(page, "retour au mur");
  await expect(page.locator("#voile")).toBeHidden();
});

test("l'aide est une vraie boîte de dialogue", async ({ page }) => {
  await ouvrirParc(page);
  const aide = page.getByRole("button", { name: "Aide et exemples" });
  await aide.focus();
  await page.keyboard.press("Enter");
  const guide = page.getByRole("dialog", { name: "Parcourir le mur" });
  await expect(guide).toBeVisible();
  expect(await guide.evaluate((el) => el.matches(":modal") && el.contains(document.activeElement))).toBe(true);
  await page.keyboard.press("Escape");
  await expect(guide).toBeHidden();
  await expect(aide).toBeFocused();
  await aide.click();
  await guide.getByRole("button", { name: "Zoome sur Clairière" }).click();
  await expect(guide).toBeHidden();
  await expect(panneau(page)).toHaveAccessibleName("Clairière");
});

test("balayage : au doigt ou à la souris, et à deux doigts sur le pavé tactile, un pas par geste", async ({ page }) => {
  await ouvrirParc(page);
  await commander(page, "Rivière");
  await commander(page, "1");
  await expect(panneau(page)).toHaveAccessibleName("Gué");
  const boite = (await panneau(page).boundingBox())!;
  const [x, y] = [boite.x + boite.width / 2, boite.y + 30];
  await page.mouse.move(x + 100, y);
  await page.mouse.down();
  await page.mouse.move(x - 60, y, { steps: 4 });
  await page.mouse.up();
  await expect(panneau(page)).toHaveAccessibleName("Méandre");
  // Un geste du pavé tactile : beaucoup de petits coups, puis l'élan. Un seul pas.
  for (let i = 0; i < 12; i++) await page.mouse.wheel(30, 0);
  await expect(panneau(page)).toHaveAccessibleName("Passerelle");
  await page.waitForTimeout(300);
  await page.mouse.wheel(-90, 0);
  await expect(panneau(page)).toHaveAccessibleName("Méandre");
});

test("aux deux bouts de la page, Tab rend le focus à la barre ; pas depuis l'aide", async ({ page, suivant, precedent }) => {
  await ouvrirParc(page);
  const recu = () => page.evaluate(() => (window as unknown as { recu: string[] }).recu.map((m) => JSON.parse(m).contenu));
  await page.locator("#accueil").focus();
  await page.keyboard.press(precedent);
  expect(await recu()).toEqual(["debut"]);
  await page.getByRole("button", { name: "Valider" }).focus();
  await page.keyboard.press(suivant);
  expect(await recu()).toEqual(["debut", "fin"]);
  await page.getByRole("button", { name: "Aide et exemples" }).click();
  for (let i = 0; i < 14; i++) await page.keyboard.press(suivant);
  expect(await recu()).toEqual(["debut", "fin"]);
});

/** Ce que la coque fait quand elle accorde, ou retire, tout l'écran. */
const accorder = (page: Page, oui: boolean) =>
  page.evaluate((detail) => window.dispatchEvent(new CustomEvent("alpaga-plein-ecran", { detail })), oui);
const recus = (page: Page) => page.evaluate(() => (window as unknown as { recu: string[] }).recu.map((m) => JSON.parse(m).contenu));

test("plein écran : demandé sur un geste, quitté par le bouton ou par Échap depuis le mur", async ({ page, suivant }) => {
  // Sans animation : une fiche qui s'ouvre se mesure à sa taille finale.
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.setViewportSize({ width: 1920, height: 1080 });
  await ouvrirParc(page, GRAND_MUR);
  expect(await recus(page)).toEqual([]);
  await page.getByRole("button", { name: "Plein écran" }).click();
  expect(await recus(page)).toEqual(["plein-ecran"]);
  // La page ne le croit pas tant que la coque ne l'a pas dit.
  await expect(page.locator("html")).not.toHaveAttribute("data-plein");
  await accorder(page, true);
  const quitter = page.getByRole("button", { name: "Quitter le plein écran" });
  await expect(quitter).toBeInViewport();
  // Au toucher : 44 px au moins, partout, fiche et liste comprises.
  const petites = () =>
    page.locator("button:visible").evaluateAll((els) => els.filter((el) => Math.min(el.getBoundingClientRect().width, el.getBoundingClientRect().height) < 43.9).map((el) => el.textContent));
  expect(await petites()).toEqual([]);
  await page.locator("#departements button").first().click();
  expect(await petites()).toEqual([]);
  // Échap remonte d'abord ; au mur seulement, il quitte le plein écran.
  await page.keyboard.press("2");
  for (let i = 0; i < 2; i++) await page.keyboard.press("Escape");
  await expect(page.locator("#voile")).toBeHidden();
  expect(await recus(page)).toEqual(["plein-ecran"]);
  await page.keyboard.press("Escape");
  expect(await recus(page)).toEqual(["plein-ecran", "fin-plein-ecran"]);
  // La barre n'est pas là pour recevoir le focus : il tourne dans la page.
  await page.getByRole("button", { name: "Valider" }).focus();
  await page.keyboard.press(suivant);
  await expect(page.locator("#accueil")).toBeFocused();
  expect(await recus(page)).toHaveLength(2);
  await accorder(page, false);
  await expect(page.getByRole("button", { name: "Plein écran", exact: true })).toBeVisible();
});

test("la voix : ouverte par la coque, coupée par elle, et rien ne part sans geste", async ({ page, browserName }) => {
  test.skip(browserName === "chromium", "Playwright n'y sert pas le module du processeur de son ; l'app Mac est dans WebKit");
  await page.addInitScript(() => {
    // Un micro simulé : une piste muette, dont on suit l'arrêt.
    const ouvrir = async () => {
      const piste = new AudioContext().createMediaStreamDestination().stream.getAudioTracks()[0];
      Object.assign(window, { piste });
      return new MediaStream([piste]);
    };
    Object.defineProperty(navigator, "mediaDevices", { value: { getUserMedia: ouvrir } });
  });
  await ouvrirParc(page, { ...GRAND_MUR, produits: DEMO, voix: true });
  const micro = page.locator("#micro");
  const moteur = (detail: object) => page.evaluate((d) => window.dispatchEvent(new CustomEvent("alpaga-voix", { detail: d })), detail);
  await expect(micro).toHaveText("Parler");
  expect(await recus(page)).toEqual([]);
  // Refusé : la raison se lit, et rien n'est ouvert.
  await micro.click();
  expect(await recus(page)).toEqual(["ouvrir"]);
  await moteur({ etat: "refus", raison: "Un autre onglet se sert du micro." });
  await expect(etat(page)).toHaveText("Un autre onglet se sert du micro.");
  await expect(micro).toHaveAttribute("aria-pressed", "false");
  // Accordé : le signe se voit, fiche ouverte comprise.
  await micro.click();
  await moteur({ etat: "pret" });
  await expect(micro).toHaveText("Micro ouvert, couper");
  await moteur({ etat: "texte", rang: 1, texte: "Zoome sur Phare." });
  await expect(panneau(page)).toHaveAccessibleName("Phare");
  await expect(etat(page)).toContainText("Entendu «\u00a0Zoome sur Phare.\u00a0»");
  await expect(micro).toBeInViewport();
  expect((await recus(page)).at(-1)).toBe("compris");
  // Une conversation n'efface rien ; un nom mal écrit demande une seconde lecture.
  const avant = (await recus(page)).length;
  await moteur({ etat: "texte", rang: 2, texte: "Je te rappelle dans cinq minutes, promis." });
  await expect(panneau(page)).toHaveAccessibleName("Phare");
  expect(await recus(page)).toHaveLength(avant);
  await moteur({ etat: "texte", rang: 3, texte: "Zoom sur, Bel vais d’air" });
  const rangs = (await recus(page)).at(-1).split(",").map(Number);
  expect(rangs.map((i: number) => DEMO[i].nom)).toContain("Belvédère");
  await moteur({ etat: "texte", rang: 3, texte: "Zoome sur Belvédère", seconde: true });
  await expect(panneau(page)).toHaveAccessibleName("Belvédère");
  // La coque coupe : la page le dit, et ne tient plus rien.
  await moteur({ etat: "coupe", raison: "trois minutes sans ordre" });
  await expect(micro).toHaveText("Parler");
  await expect(etat(page)).toHaveText(/^Micro coupé\s?: trois minutes sans ordre\.$/);
  expect(await page.evaluate(() => (window as unknown as { piste: MediaStreamTrack }).piste.readyState)).toBe("ended");
  // Un texte arrivé après la coupure est oublié.
  await moteur({ etat: "texte", rang: 4, texte: "Retour au mur" });
  await expect(panneau(page)).toHaveAccessibleName("Belvédère");
});

test("Grist : les produits gardés, puis relus, sans perdre sa place", async ({ page }) => {
  const garde = { ...GRAND_MUR, source: "Table d’essai", date: "", produits: DEMO, lecture: { quand: Date.UTC(2026, 0, 5, 9), ignorees: 0, erreur: null } };
  const rendre = (detail: object) => page.evaluate((d) => window.dispatchEvent(new CustomEvent("alpaga-parc", { detail: d })), detail);
  await ouvrirParc(page, garde);
  const relire = page.locator("#actualiser");
  const source = page.locator("#source");
  // À l'ouverture : une demande, et les produits d'avant avec leur date.
  await expect(relire).toHaveText("Lecture…");
  expect(await recus(page)).toHaveLength(1);
  await expect(source).toContainText(/^Table d’essai · lu le 5 janvier 2026/);
  await tuile(page, "Phare").click();
  await expect(panneau(page)).toHaveAccessibleName("Phare");
  // Relus, avec un produit de plus : la fiche ouverte le reste.
  const plus = [{ nom: "Embarcadère", departement: "Estuaire", phase: 1, audience: 2 }, ...DEMO];
  await rendre({ ...garde, produits: plus, lecture: { quand: Date.UTC(2026, 0, 6, 9), ignorees: 2, erreur: null } });
  await expect(panneau(page)).toHaveAccessibleName("Phare");
  await expect(page.locator("#accueil")).toHaveText("33 produits");
  await expect(source).toContainText(/lu le 6 janvier 2026.* · 2 lignes non reprises$/);
  await expect(relire).toHaveText("Actualiser");
  await page.keyboard.press("Escape");
  await expect(page.locator("#voile")).toBeHidden();
  // Échec : les données restent, avec leur date et la raison. Pas de relance.
  await relire.click();
  // Pendant la lecture, un second clic ne demande rien.
  await relire.click({ force: true });
  expect(await recus(page)).toHaveLength(2);
  await rendre({ ...garde, produits: plus, lecture: { quand: Date.UTC(2026, 0, 6, 9), ignorees: 2, erreur: "le serveur est injoignable" } });
  await expect(page.locator("#echec")).toHaveText(/^Produits non relus\s*: le serveur est injoignable\.$/);
  await expect(etat(page)).toHaveText(/^Produits non relus\s?: le serveur est injoignable\.$/);
  await expect(source).toContainText("lu le 6 janvier 2026");
  await expect(page.locator("#accueil")).toHaveText("33 produits");
  await page.waitForTimeout(300);
  expect(await recus(page)).toHaveLength(2);
});

test("sans Grist, ni bouton « Actualiser » ni demande", async ({ page }) => {
  await ouvrirParc(page);
  await expect(page.locator("#actualiser")).toBeHidden();
  await expect(page.locator("#echec")).toBeHidden();
  expect(await recus(page)).toEqual([]);
});

test("sans la voix, aucun bouton de micro", async ({ page }) => {
  await ouvrirParc(page);
  await expect(page.locator("#micro")).toBeHidden();
});

test("contrastes : 4,5:1 pour les textes, 3:1 pour les contours", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await ouvrirParc(page);
  for (let i = 0; i < 5; i++) {
    expect(await contraste(page.locator(".groupe").nth(i).locator(".tuile span")), `tuile ${i}`).toBeGreaterThanOrEqual(4.5);
    expect(await contraste(page.locator(".repere").nth(i)), `repère ${i}`).toBeGreaterThanOrEqual(4.5);
  }
  for (const quoi of ["#etat", "#source", "#entete", "#departements .etiquette", "#accueil"])
    expect(await contraste(page.locator(quoi)), quoi).toBeGreaterThanOrEqual(4.5);
  for (const quoi of ["#formulaire", "#aide"]) expect(await contraste(page.locator(quoi), "borderTopColor"), quoi).toBeGreaterThanOrEqual(3);
  await tuile(page, "Phare").focus();
  await page.keyboard.press("ArrowRight");
  await page.keyboard.press("ArrowLeft");
  expect(await contraste(tuile(page, "Phare"))).toBeGreaterThanOrEqual(4.5);
  expect(await contraste(tuile(page, "Phare"), "outlineColor")).toBeGreaterThanOrEqual(3);
  await page.locator("#departements button").nth(1).click();
  for (const quoi of [".option strong", ".option small", ".option .etiquette", "#panneau .discret"])
    expect(await contraste(page.locator(quoi)), quoi).toBeGreaterThanOrEqual(4.5);
  await page.keyboard.press("1");
  for (const quoi of ["#panneau h2", ".faits dt", ".faits dd", ".pages span"])
    expect(await contraste(page.locator(quoi)), quoi).toBeGreaterThanOrEqual(4.5);
  await commander(page, "xyzzy");
  expect(await contraste(etat(page))).toBeGreaterThanOrEqual(4.5);
});

/** Le mur au vrai volume : 225 produits inventés, noms longs et capitales compris. */
const GRAND_MUR = {
  titre: "Le PARC", entete: "Organisation fictive", source: "Inventé", date: "hier",
  produits: Array.from({ length: 225 }, (_, i) => ({
    nom: ["PHARE", "Champignonnière", "OBSERVATOIRE-DES-MARÉES-ET-COURANTS", "Gué 2", "Meule de foin", "TÉLÉPHÉRIQUE", "Sentier des écureuils roux"][i % 7] + (i % 4 ? "" : ` ${i}`),
    departement: `D${Math.floor(i / 45) + 1}`, phase: i % 7, audience: i % 7,
  })),
};

for (const [width, height, plancher] of [[1280, 760, 14], [1920, 1080, 16], [3840, 2160, 32]] as const)
  test(`225 tuiles à ${width} × ${height} : ${plancher} px au moins, et rien de coupé net`, async ({ page }) => {
    await page.setViewportSize({ width, height });
    await ouvrirParc(page, GRAND_MUR);
    const vu = await page.evaluate(() => {
      const mur = document.getElementById("mur")!;
      const petits = [...document.querySelectorAll("body *")].filter(
        (el) => [...el.childNodes].some((n) => n.nodeType === 3 && n.textContent!.trim()) && el.getClientRects().length && parseFloat(getComputedStyle(el).fontSize) < 14,
      );
      const spans = [...mur.querySelectorAll(".tuile span")];
      return {
        taille: parseFloat(getComputedStyle(mur).fontSize),
        defile: mur.scrollHeight > mur.clientHeight + 1,
        petits: petits.map((el) => el.id || el.className),
        // Les points de suspension dépassent de quelques pixels dans Chromium.
        deborde: spans.filter((el) => el.scrollWidth > el.clientWidth + 6).map((el) => el.textContent),
        cesures: spans.some((el) => el.textContent!.includes("\u00ad")),
      };
    });
    console.log(`${width}×${height} : ${vu.taille} px, défile : ${vu.defile}`);
    expect(vu.taille).toBeGreaterThanOrEqual(plancher);
    expect([vu.petits, vu.deborde, vu.cesures]).toEqual([[], [], true]);
    // Ce qui dépasse s'atteint : la dernière tuile vient à l'écran avec le focus.
    await page.locator(".tuile").last().focus();
    await expect(page.locator(".tuile").last()).toBeInViewport({ ratio: 0.9 });
  });

for (const [nom, width, height] of [
  ["960 px", 960, 600],
  ["200 %", 480, 360],
] as const)
  test(`à ${nom}, tout s'atteint et se lit, sans défilement de côté`, async ({ page }) => {
    await page.setViewportSize({ width, height });
    await ouvrirParc(page);
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
    for (const cible of await page.locator("button:visible").all()) {
      const boite = await cible.boundingBox();
      expect(boite && Math.min(boite.width, boite.height), (await cible.textContent()) ?? "").toBeGreaterThanOrEqual(24);
    }
    for (const p of ["Clairière", "Meule de foin"]) {
      await tuile(page, p).focus();
      await expect(tuile(page, p)).toBeInViewport({ ratio: 0.9 });
      expect(await tuile(page, p).locator("span").evaluate((el) => el.clientHeight > 8)).toBe(true);
    }
    await page.keyboard.press("Enter");
    await expect(panneau(page)).toBeFocused();
    await expect(panneau(page).getByRole("button", { name: /Remonter d’un niveau/ })).toBeInViewport();
  });

test("mouvement réduit : la fiche s'ouvre et se ferme sans animation", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await ouvrirParc(page);
  await tuile(page, "Dune").click();
  expect(await page.evaluate(() => document.getAnimations().length)).toBe(0);
  await page.keyboard.press("Escape");
  await expect(page.locator("#voile")).toBeHidden();
  await expect(tuile(page, "Dune")).toBeFocused();
});

test("le bas des lettres (g, p, q) tient dans la tuile, avec la police de Windows aussi", async ({ page }) => {
  await ouvrirParc(page);
  // Segoe UI, en parts du corps : elle monte de 1,079 et descend de 0,251.
  const manques = await page.locator("#mur span").evaluateAll((textes) =>
    textes.map((texte) => {
      const style = getComputedStyle(texte);
      const corps = parseFloat(style.fontSize);
      const ligne = parseFloat(style.lineHeight) / corps;
      const sousLaLigne = (ligne + 1.079 - 0.251) / 2 + 0.251 - ligne;
      return sousLaLigne - parseFloat(style.paddingBottom) / corps;
    }),
  );
  expect(manques.length).toBeGreaterThan(20);
  expect(Math.max(...manques)).toBeLessThanOrEqual(0);
});

test.describe("dans la barre", () => {
  test("l'onglet arrive vide, le chat devant ; son action ouvre la page", async ({ page }) => {
    await ouvrir(page, "parc");
    expect(await onglets(page)).toEqual(["chat*", "parc"]);
    await onglet(page, "Le PARC").click();
    const vide = page.getByRole("tabpanel", { name: "Le PARC" });
    await expect(vide).toContainText("Le mur des produits n’est pas ouvert.");
    await vide.getByRole("button", { name: "Ouvrir le PARC" }).click();
    await expect(page.getByRole("tabpanel")).toHaveCount(0);
    expect(await onglets(page)).toEqual(["chat", "parc*"]);
    await page.getByRole("button", { name: "Fermer l’onglet Le PARC", exact: true }).click();
    await expect(liste(page)).toHaveCount(0);
  });

  test("la page ne s'est pas ouverte : l'onglet dit pourquoi, et on peut réessayer", async ({ page }) => {
    await ouvrir(page, "echec");
    const vide = page.getByRole("tabpanel", { name: "Le PARC" });
    await expect(vide.getByRole("alert")).toHaveText("L’onglet ne s’est pas ouvert : il demande une version plus récente.");
    await vide.getByRole("button", { name: "Ouvrir le PARC" }).click();
    await expect(page.getByRole("tabpanel")).toHaveCount(0);
  });

  test("à côté d'un autre onglet, chacun garde son nom, son icône et ce que fermer entraîne", async ({ page }) => {
    await ouvrir(page, "deux");
    await expect(page.getByRole("tab")).toHaveCount(3);
    await expect(onglet(page, "Le PARC")).toHaveAccessibleName("Le PARC");
    await expect(page.getByRole("button", { name: "Fermer l’onglet Le PARC", exact: true })).toBeVisible();
    await expect(page.getByRole("button", { name: "Fermer l’onglet Studio et arrêter", exact: true })).toBeVisible();
    await page.keyboard.press("Meta+2");
    expect(await onglets(page)).toEqual(["chat", "studio*", "parc"]);
    await page.keyboard.press("Meta+3");
    await expect(page).toHaveTitle("Le PARC – Alpaga");
  });
});
