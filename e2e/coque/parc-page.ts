// Ce que les essais du PARC partagent : la page servie comme la coque la sert, et de quoi la lire.

import { expect, type Page } from "@playwright/test";

import demonstration from "../../src-tauri/src/parc/demonstration.json" with { type: "json" };
import politiques from "./politiques.json" with { type: "json" };

export const DEMO = demonstration.produits;
const DOSSIER = "src-tauri/src/parc";
/**
 * Les en-têtes de la coque, écrits par elle (`politiques.json`, tenu par un essai de `parc.rs`).
 * Chaque moteur joue ceux de son système : Chromium est celui de Windows, WebKit celui du Mac.
 * Avec la voix, la page a le droit d'ouvrir le micro ; sans elle, non.
 */
const enTetes = (page: Page, voix: boolean) =>
  politiques[voix ? "voix" : "sans"][page.context().browser()!.browserType().name() === "webkit" ? "mac" : "windows"];
const TYPES: Record<string, string> = { html: "text/html", css: "text/css", js: "text/javascript" };

/** Ouvre la page du PARC ; rend ce qu'elle a demandé hors d'elle, et ses erreurs. */
export async function ouvrirParc(page: Page, donnees?: unknown) {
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
    const servies = typeof donnees === "function" ? donnees() : donnees;
    if (nom === "parc.json" && servies) return route.fulfill({ json: servies });
    if (nom === "parc.json") return route.fulfill({ path: `${DOSSIER}/demonstration.json`, contentType: "application/json" });
    const type = TYPES[nom.split(".").pop() ?? ""];
    if (!type || nom === "favicon.ico") return route.fulfill({ status: 404 });
    return route.fulfill({
      path: `${DOSSIER}/${nom}`,
      contentType: `${type}; charset=utf-8`,
      headers: nom === "index.html" ? enTetes(page, !!servies?.voix) : {},
    });
  });
  await page.goto("http://parc.localhost/index.html");
  await expect(page.locator("html")).toHaveAttribute("data-pret", "oui");
  return { ailleurs, erreurs };
}

export const tuile = (page: Page, nom: string) => page.locator("#mur").getByRole("button", { name: new RegExp(`^${nom},`) });
export const panneau = (page: Page) => page.locator("#panneau");
export const champ = (page: Page) => page.getByRole("textbox", { name: "Commande ou nom de produit" });
/** Celui du pied. L'aide ouverte a le sien (`guetter`). */
export const etat = (page: Page) => page.locator("#etat");
/** Ce qui se lit à la place de l'état, annoncé ou non. */
export const phrase = (page: Page) => page.locator("#phrase");
export const commander = async (page: Page, texte: string) => {
  await champ(page).fill(texte);
  await page.keyboard.press("Enter");
};

/** Ce que la coque fait quand elle accorde, ou retire, tout l'écran. */
export const accorder = (page: Page, oui: boolean) =>
  page.evaluate((detail) => window.dispatchEvent(new CustomEvent("alpaga-plein-ecran", { detail })), oui);
/** Ce que la coque dit une fois la vue réglée : la taille du texte, 1 pour 100 %. */
export const direLaTaille = (page: Page, zoom: unknown) =>
  page.evaluate((detail) => window.dispatchEvent(new CustomEvent("alpaga-taille-du-texte", { detail })), zoom);
export const recus = (page: Page) => page.evaluate(() => (window as unknown as { recu: string[] }).recu.map((m) => JSON.parse(m).contenu));

/** Tout ce que la page a dit au moteur, en entier. */
export const messages = (page: Page) => page.evaluate(() => (window as unknown as { recu: string[] }).recu.map((m) => JSON.parse(m)));

/** Des produits lus à la source, comme le moteur les donne (`parc.rs`, `Served`). */
export const lus = (produits: unknown[], lecture = {}) => ({
  titre: "Le PARC", entete: "Organisation fictive", source: "Table inventée", date: "", produits, demonstration: null,
  lecture: { quand: Date.UTC(2026, 0, 5, 9, 30), ignorees: 0, erreur: null, ...lecture },
});
/** Ce que le moteur envoie à la page quand une lecture finit, bien ou mal. */
export const rendre = (page: Page, donnees: unknown) =>
  page.evaluate((detail) => window.dispatchEvent(new CustomEvent("alpaga-source", { detail })), donnees);

/** Ce que la coque dit quand l'onglet passe devant, ou n'y est plus. */
export const devant = (page: Page, oui: boolean) =>
  page.evaluate((detail) => window.dispatchEvent(new CustomEvent("alpaga-devant", { detail })), oui);

/** Un grand mur : 240 produits inventés, noms longs et capitales compris. */
export const GRAND_MUR = {
  titre: "Le PARC", entete: "Organisation fictive", source: "Inventé", date: "hier",
  produits: Array.from({ length: 240 }, (_, i) => ({
    nom: ["MARÉE", "Champignonnière", "OBSERVATOIRE-DES-MARÉES-ET-COURANTS", "Gué 2", "Meule de foin", "TÉLÉPHÉRIQUE", "Sentier des écureuils roux"][i % 7] + (i % 4 ? "" : ` ${i}`),
    departement: `D${Math.floor(i / 48) + 1}`, phase: i % 7, audience: i % 7,
  })),
};

/** Le milieu d'un bouton du panneau, une fois tout posé : là où une main vise, puis appuie sans attendre. */
export async function viser(page: Page, nom: string | RegExp) {
  await expect(page.locator(".bouge")).toHaveCount(0);
  await page.evaluate(() => Promise.all(document.getAnimations().map((a) => a.finished.catch(() => {}))));
  const { x, y, width, height } = (await panneau(page).getByRole("button", { name: nom }).boundingBox())!;
  return [x + width / 2, y + height / 2] as const;
}
/** Un département de 40 produits : trois pages pleines, et une dernière plus courte. */
export const QUATRE_PAGES = { ...GRAND_MUR, produits: GRAND_MUR.produits.slice(0, 40) };

/** Un micro simulé, et la liste de ce qu'un lecteur d'écran annoncerait. */
export async function simulerLeMicro(page: Page) {
  await page.addInitScript(() => {
    // Le processeur de son n'est pas le sujet, et Playwright ne sert pas son module dans
    // Chromium, le moteur de Windows : un nœud ordinaire tient sa place.
    AudioWorklet.prototype.addModule = async () => {};
    Object.assign(window, { AudioWorkletNode: function (son: AudioContext) { return Object.assign(window, { noeud: Object.assign(son.createGain(), { port: {} }) }).noeud; } });
    Object.defineProperty(navigator, "mediaDevices", {
      value: { getUserMedia: async () => new AudioContext().createMediaStreamDestination().stream },
    });
    // Ce qu'un lecteur d'écran annoncerait : chaque texte posé dans l'état. Vidé, il ne dit rien.
    const dits: string[] = [];
    Object.assign(window, { dits });
    document.addEventListener("DOMContentLoaded", () =>
      new MutationObserver(() => dits.push(...[document.getElementById("etat")!.textContent!].filter(Boolean))).observe(document.getElementById("etat")!, { childList: true, characterData: true, subtree: true }),
    );
  });
}
/**
 * Ce qu'un lecteur d'écran annonce vraiment, à partir d'ici : l'état, quand son texte a changé d'une
 * image à l'autre. Le même texte, reposé d'un coup, ne s'annonce pas (NVDA, #1241). L'aide ouverte,
 * celui du pied est inerte, et se tait : c'est le sien qui parle. Rend aussi ce qui s'est lu dans le
 * pied : un vide y serait un clignotement.
 */
export async function guetter(page: Page) {
  await page.evaluate(() => {
    const lire = (id: string) => document.getElementById(id)!.textContent!;
    const vu = { annonces: [] as string[], lus: [lire("phrase")] };
    Object.assign(window, { guet: vu });
    const guide = document.getElementById("guide") as HTMLDialogElement;
    const dit = () => (guide.open ? "guide-etat" : "etat");
    let [qui, avant] = [dit(), lire(dit())];
    const regarder = () => {
      const [ici, ecrit] = [lire(dit()), lire("phrase")];
      if (qui === dit() && ici !== avant && ici) vu.annonces.push(ici);
      qui = dit();
      if (ecrit !== vu.lus.at(-1)) vu.lus.push(ecrit);
      avant = ici;
      requestAnimationFrame(regarder);
    };
    requestAnimationFrame(regarder);
  });
  // Trois images de plus : ce qui vient d'être écrit a eu le temps d'être vu.
  const guet = () =>
    page.evaluate(async () => {
      for (let i = 0; i < 3; i++) await new Promise(requestAnimationFrame);
      return (window as unknown as { guet: { annonces: string[]; lus: string[] } }).guet;
    });
  return { annonces: async () => (await guet()).annonces, lus: async () => (await guet()).lus };
}
/** Une phrase dite dans ce micro : une demi-seconde de son, puis le silence qui la finit. */
export const dicter = (page: Page) =>
  page.evaluate(() => {
    const { port } = (window as unknown as { noeud: { port: { onmessage(e: { data: Float32Array }): void } } }).noeud;
    for (let i = 0; i < 80; i++) port.onmessage({ data: new Float32Array(1024).fill(i < 25 ? 0.2 : 0) });
  });
/** Ce que la coque dit à la page. Elle rend à chaque coupure le numéro de l'écoute coupée. */
export const moteurDe = (page: Page) => (detail: object) =>
  page.evaluate((d) => window.dispatchEvent(new CustomEvent("alpaga-voix", { detail: d })), detail);

/** Recharge la page, comme la coque le fait sous Windows pour couper le micro. */
export async function recharger(page: Page) {
  await page.reload();
  await expect(page.locator("html")).toHaveAttribute("data-pret", "oui");
}
