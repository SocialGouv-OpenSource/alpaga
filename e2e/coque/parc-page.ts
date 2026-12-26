// Ce que les essais du PARC partagent : la page servie comme la coque la sert, et de quoi la lire.

import { expect, type Page } from "@playwright/test";

import demonstration from "../../src-tauri/src/parc/demonstration.json" with { type: "json" };
import politiques from "./politiques.json" with { type: "json" };

export const DEMO = demonstration.produits;
const DOSSIER = "src-tauri/src/parc";
/**
 * Les en-têtes de la coque, écrits par elle (`politiques.json`, tenu par un essai de `parc.rs`).
 * Chaque moteur joue ceux de son système : Chromium est celui de Windows, WebKit celui du Mac.
 */
const enTetes = (page: Page) => politiques[page.context().browser()!.browserType().name() === "webkit" ? "mac" : "windows"];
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
    if (nom === "parc.json" && donnees) return route.fulfill({ json: typeof donnees === "function" ? donnees() : donnees });
    if (nom === "parc.json") return route.fulfill({ path: `${DOSSIER}/demonstration.json`, contentType: "application/json" });
    const type = TYPES[nom.split(".").pop() ?? ""];
    if (!type || nom === "favicon.ico") return route.fulfill({ status: 404 });
    return route.fulfill({
      path: `${DOSSIER}/${nom}`,
      contentType: `${type}; charset=utf-8`,
      headers: nom === "index.html" ? enTetes(page) : {},
    });
  });
  await page.goto("http://parc.localhost/index.html");
  await expect(page.locator("html")).toHaveAttribute("data-pret", "oui");
  return { ailleurs, erreurs };
}

export const tuile = (page: Page, nom: string) => page.locator("#mur").getByRole("button", { name: new RegExp(`^${nom},`) });
export const panneau = (page: Page) => page.locator("#panneau");
export const champ = (page: Page) => page.getByRole("textbox", { name: "Commande ou nom de produit" });
export const etat = (page: Page) => page.getByRole("status");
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
