// Outils des essais de la barre d'onglets, sur sa simulation dans le navigateur.

import { expect, test as base, type Browser, type BrowserContext, type Locator, type Page } from "@playwright/test";
import { rendreMuet } from "../outils";

interface Clavier {
  /**
   * Touche du contrôle suivant. Dans WebKit sur Mac, Tab seul n'atteint que les champs de
   * texte, comme dans l'app quand le réglage « Navigation au clavier » du système est coupé ;
   * Option+Tab atteint tout.
   */
  suivant: string;
  precedent: string;
}

export const test = base.extend<Clavier>({
  // Aucun son dans les haut-parleurs (#1618), ni de la page, ni d'une fenêtre qu'elle ouvre (#1633).
  // En premier : avant tout script qu'un essai pose.
  page: async ({ page }, use) => {
    await page.context().addInitScript(rendreMuet);
    await use(page);
  },
  suivant: async ({ browserName }, use) => {
    await use(browserName === "webkit" && process.platform === "darwin" ? "Alt+Tab" : "Tab");
  },
  precedent: async ({ suivant }, use) => {
    await use(`Shift+${suivant}`);
  },
});

export { expect };

/**
 * Une page créée à la main, muette comme celle de `test` (#1618) : dans un navigateur lancé par
 * l'essai, ou dans un contexte à lui. Le seul `newPage` de ce dossier, ce que garde
 * `src/coque/essais-muets.test.ts`.
 */
export async function pageMuette(chez: Browser | BrowserContext): Promise<Page> {
  const page = await chez.newPage();
  await page.context().addInitScript(rendreMuet);
  return page;
}

export type Scenario = "studio" | "epingle" | "seances" | "cinq" | "douze" | "attention" | "alerte" | "tableau" | "echec" | "deux";

export const SCENARIOS: Scenario[] = ["studio", "epingle", "seances", "cinq", "douze", "attention", "alerte", "tableau", "echec", "deux"];

/** Ouvre la simulation de la barre dans un scénario, comme dans l'app Mac (`?mac`). */
export async function ouvrir(page: Page, scenario: Scenario) {
  await page.goto(`/?mac&onglets=${scenario}`);
  await expect(liste(page)).toBeVisible();
  await expect(page.locator("main .msg[data-id]").first()).toBeAttached();
}

export const liste = (page: Page) => page.getByRole("tablist", { name: "Onglets d’Alpaga" });

/** Un onglet, par le début de son nom dit. */
export const onglet = (page: Page, nom: string) => page.getByRole("tab", { name: new RegExp(`^${nom}`) });

/** Les identifiants des onglets, dans l'ordre de la barre ; une étoile sur celui qui est devant. */
export async function onglets(page: Page): Promise<string[]> {
  return page.locator('[role="tab"]').evaluateAll((tabs) =>
    tabs.map((tab) => tab.id.replace("coque-onglet-", "") + (tab.getAttribute("aria-selected") === "true" ? "*" : "")),
  );
}

/** Ce que la barre a annoncé elle-même (le chat recouvert est inerte), ou ce que le chat a annoncé. */
export async function annonce(page: Page): Promise<string> {
  const zone = page.locator(".coque-annonce");
  const barre = (await zone.count()) ? ((await zone.first().textContent()) ?? "") : "";
  const dit = page.locator(".live-region .sr-only");
  const chat = (await dit.count()) ? ((await dit.first().textContent()) ?? "") : "";
  return `${barre.trim()} | ${chat.trim()}`;
}

/**
 * L'élément est entièrement à l'écran, de gauche à droite : dans la fenêtre, et, pour un
 * onglet qui défile, ni sous le chat collé à gauche, ni sous les boutons de défilement.
 * Tout se lit en une fois, donc dans une seule mise en page. C'est l'état de l'instant : après un
 * `focus()`, WebKit ne fait défiler qu'à la tâche suivante, et il faut l'attendre (`expect.poll`).
 */
export async function aLEcran(page: Page, cible: Locator): Promise<boolean> {
  return cible.evaluate((el, largeur) => {
    // Un élément sans boîte n'est nulle part : `getBoundingClientRect` le dirait en 0.
    const boite = (de: Element) => (de.getClientRects().length ? de.getBoundingClientRect() : null);
    const ici = boite(el);
    if (!ici) return false;
    const chat = document.querySelector("#coque-onglet-chat")!;
    const debut = el === chat ? 0 : (boite(chat)?.right ?? 0) - 1;
    const fin = boite(document.querySelector(".coque-defilement")!)?.left ?? largeur;
    return ici.left >= debut && ici.right <= fin + 0.5;
  }, page.viewportSize()?.width ?? 0);
}

/** Le nom dit de l'élément qui a le focus. */
export function focus(page: Page): Promise<string> {
  return page.evaluate(() => {
    const el = document.activeElement;
    if (!el || el === document.body) return "(rien)";
    return el.getAttribute("aria-label") || el.textContent?.trim() || el.tagName.toLowerCase();
  });
}

/** Rapport de contraste entre la couleur d'un élément (`quoi`) et le fond réellement peint derrière lui. */
export async function contraste(cible: Locator, quoi: "color" | "outlineColor" | "borderTopColor" = "color"): Promise<number> {
  return cible.first().evaluate((el, propriete) => {
    const lire = (texte: string): [number, number, number, number] => {
      const parts = texte.match(/[\d.]+/g)?.map(Number) ?? [0, 0, 0, 1];
      return [parts[0], parts[1], parts[2], parts[3] ?? 1];
    };
    const sur = (dessus: number[], dessous: number[]) => {
      const a = dessus[3];
      return [0, 1, 2].map((i) => dessus[i] * a + dessous[i] * (1 - a));
    };
    // Le fond : les fonds des ancêtres, du plus lointain au plus proche, sur du blanc.
    const fonds: [number, number, number, number][] = [];
    const depart = propriete === "color" ? el : el.parentElement;
    for (let n: Element | null = depart; n; n = n.parentElement) fonds.unshift(lire(getComputedStyle(n).backgroundColor));
    let fond = [255, 255, 255];
    for (const couche of fonds) fond = sur(couche, fond);
    const couleur = sur(lire(getComputedStyle(el)[propriete]), fond);
    const luminance = (rgb: number[]) => {
      const [r, g, b] = rgb.map((v) => {
        const c = v / 255;
        return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
      });
      return 0.2126 * r + 0.7152 * g + 0.0722 * b;
    };
    const [clair, fonce] = [luminance(couleur), luminance(fond)].sort((a, b) => b - a);
    return Math.round(((clair + 0.05) / (fonce + 0.05)) * 100) / 100;
  }, quoi);
}
