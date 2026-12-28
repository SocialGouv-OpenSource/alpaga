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
  // Aucun son dans les haut-parleurs (#1618). En premier : avant tout script qu'un essai pose.
  page: async ({ page }, use) => {
    await page.addInitScript(rendreMuet);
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
  await page.addInitScript(rendreMuet);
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
 */
export async function aLEcran(page: Page, cible: Locator): Promise<boolean> {
  const boite = await cible.boundingBox();
  if (!boite) return false;
  const chat = page.locator("#coque-onglet-chat");
  const estChat = (await cible.getAttribute("id")) === "coque-onglet-chat";
  const gauche = estChat ? 0 : ((await chat.boundingBox()) ?? { x: 0, width: 0 });
  const debut = typeof gauche === "number" ? 0 : gauche.x + gauche.width - 1;
  const boutons = await page.locator(".coque-defilement").boundingBox();
  const fin = boutons ? boutons.x : (page.viewportSize()?.width ?? 0);
  return boite.x >= debut && boite.x + boite.width <= fin + 0.5;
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
