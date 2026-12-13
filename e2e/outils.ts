// Outils communs des essais dans les navigateurs (Playwright), en mode démo :
// dans un navigateur, Alpaga s'ouvre directement sur la démo, données fictives.
//
// Rôles et noms accessibles viennent du calcul de Playwright (WAI-ARIA, accname),
// le même dans les deux moteurs. Ce que les moteurs changent vraiment : ce qui
// prend le focus, l'ordre de Tab, ce qui est caché ou visible, les styles du focus.

import { expect, test as base, type Locator, type Page } from "@playwright/test";

export interface Options {
  /** Adresse de départ : `/?mac` montre la barre du haut de l'app Mac. */
  depart: string;
}

interface Clavier {
  /**
   * Touche du contrôle suivant. Dans WebKit sur Mac, Tab seul n'atteint que les
   * champs de texte, comme dans l'app quand le réglage « Navigation au clavier »
   * du système est coupé ; Option+Tab atteint tout, comme quand il est activé.
   */
  suivant: string;
  /** Touche du contrôle précédent. */
  precedent: string;
}

export const test = base.extend<Options & Clavier>({
  depart: ["/", { option: true }],
  suivant: async ({ browserName }, use) => {
    await use(browserName === "webkit" && process.platform === "darwin" ? "Alt+Tab" : "Tab");
  },
  precedent: async ({ suivant }, use) => {
    await use(`Shift+${suivant}`);
  },
});

export { expect };

/**
 * Écart connu, en attente de sa correction (`ticket`) : à appeler au début de
 * l'essai, qui est alors sauté, sauf avec ESSAIS_EN_ATTENTE=1 pour voir qu'il
 * échoue encore, ou qu'il passe enfin.
 */
export function enAttente(ticket: string) {
  test.fixme(!process.env.ESSAIS_EN_ATTENTE, `en attente de ${ticket}`);
}

/** Ouvre la démo et attend qu'elle soit prête. Sur le bureau, le focus est alors dans la zone de saisie. */
export async function ouvrirDemo(page: Page, depart: string) {
  await page.goto(depart);
  await expect(page.getByRole("log", { name: "Messages qui arrivent" })).toBeAttached();
}

/**
 * Remet le focus avant le premier élément de la page : le premier contrôle, puis
 * `precedent`, qui sort de la page. La touche suivante repart du début, comme
 * pour une personne qui arrive en haut de la fenêtre.
 */
export async function depuisLeDebut(page: Page, precedent: string) {
  await page.evaluate(() => {
    const premier = [
      ...document.querySelectorAll<HTMLElement>(
        "a[href], button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]",
      ),
    ].find((e) => e.tabIndex >= 0 && e.getClientRects().length > 0);
    premier?.focus();
  });
  await page.keyboard.press(precedent);
  await expect.poll(() => page.evaluate(() => document.activeElement === document.body)).toBe(true);
}

// Rôles qui doivent porter un nom (RGAA 1.1, 11.1, 11.9 ; WAI-ARIA). Les menus
// ont leur propre essai : ARIA ne l'exige pas, mais ceux d'Alpaga en ont un.
const NOMMES = [
  "button",
  "link",
  "textbox",
  "searchbox",
  "combobox",
  "checkbox",
  "radio",
  "switch",
  "slider",
  "spinbutton",
  "menuitem",
  "menuitemradio",
  "menuitemcheckbox",
  "tab",
  "option",
  "img",
  "dialog",
  "alertdialog",
] as const;

/** Contrôles, images et fenêtres sans nom accessible dans `zone`, décrits par leur HTML. */
export async function sansNom(zone: Page | Locator): Promise<string[]> {
  const trouves: string[] = [];
  for (const role of NOMMES) {
    for (const el of await zone.getByRole(role, { name: /^\s*$/ }).all()) {
      trouves.push(`${role} : ${await el.evaluate((e) => e.outerHTML.slice(0, 160))}`);
    }
  }
  return trouves;
}

/** Ce qu'on retient d'un arrêt du focus. */
export interface Arret {
  /** Zone de l'écran : « Canaux », « messages », « saisie »… */
  zone: string;
  /** Balise et nom lisible, pour les messages d'erreur. */
  quoi: string;
  /** L'élément se voit à l'écran une fois le focus posé dessus. */
  visible: boolean;
}

// Zones du bureau, de la plus précise à la plus large.
const ZONES: [string, string][] = [
  ["évitement", ".skip-links"],
  ["barre du haut", ".topbar"],
  ["Équipes", 'nav[aria-label="Équipes"]'],
  ["Canaux", 'nav[aria-label="Canaux"]'],
  ["en-tête", "main header"],
  ["saisie", "main .composer-wrap"],
  ["messages", "main"],
  ["panneau", "aside"],
  ["fenêtre", '[aria-modal="true"]'],
];

interface Releve {
  __arrets: HTMLElement[];
  __styles: string[];
  /** Aspect d'un élément et du cadre qui signale son focus (zone de saisie). */
  __aspect: (el: Element) => string;
}

/**
 * Parcourt la page avec `touche` depuis l'élément qui a le focus (ou le début),
 * jusqu'à sortir de la page ou revenir sur un élément déjà atteint. Les éléments
 * atteints et leur aspect restent dans la page, pour `focusSansIndication`.
 */
export async function parcours(page: Page, touche: string, max = 250): Promise<{ arrets: Arret[]; boucle: boolean }> {
  await page.evaluate(() => {
    const w = window as unknown as Releve;
    w.__arrets = [];
    w.__styles = [];
    const un = (e: Element | null) => {
      if (!e) return "";
      const s = getComputedStyle(e);
      return [s.outlineStyle, s.outlineWidth, s.outlineColor, s.boxShadow, s.borderColor, s.backgroundColor, s.color, s.textDecorationLine].join("|");
    };
    w.__aspect = (el) => `${un(el)}||${un(el.closest(".composer"))}`;
  });
  const arrets: Arret[] = [];
  for (let i = 0; i < max; i++) {
    await page.keyboard.press(touche);
    const arret = await page.evaluate((zones) => {
      const w = window as unknown as Releve;
      const el = document.activeElement;
      if (!(el instanceof HTMLElement) || el === document.body) return null;
      if (w.__arrets.includes(el)) return "boucle";
      w.__arrets.push(el);
      w.__styles.push(w.__aspect(el));
      const r = el.getBoundingClientRect();
      let opacite = 1;
      for (let e: Element | null = el; e; e = e.parentElement) opacite *= Number(getComputedStyle(e).opacity);
      const visible =
        r.width > 0 &&
        r.height > 0 &&
        r.bottom > 0 &&
        r.right > 0 &&
        r.top < innerHeight &&
        r.left < innerWidth &&
        opacite > 0.1 &&
        getComputedStyle(el).visibility === "visible";
      const zone = zones.find(([, sel]) => el.closest(sel))?.[0] ?? "ailleurs";
      const nom = el.getAttribute("aria-label") || (el.textContent ?? "").trim().slice(0, 40);
      return { zone, quoi: `${el.tagName.toLowerCase()} « ${nom} »`, visible };
    }, ZONES);
    if (arret === null) return { arrets, boucle: false };
    if (arret === "boucle") return { arrets, boucle: true };
    arrets.push(arret);
  }
  return { arrets, boucle: true };
}

/**
 * Arrêts du dernier `parcours` dont l'aspect ne change pas avec le focus (RGAA
 * 10.7) : contour, ombre, bord, fond, couleur ou soulignement, sur l'élément ou
 * sur le cadre de la zone de saisie.
 */
export async function focusSansIndication(page: Page): Promise<string[]> {
  return page.evaluate(() => {
    const w = window as unknown as Releve;
    (document.activeElement as HTMLElement | null)?.blur();
    return w.__arrets
      .filter((el, i) => el.isConnected && w.__aspect(el) === w.__styles[i])
      .map((el) => `${el.tagName.toLowerCase()} « ${el.getAttribute("aria-label") || (el.textContent ?? "").trim().slice(0, 40)} »`);
  });
}

/** Zones traversées, dans l'ordre, sans répéter une zone qui continue. */
export function zonesTraversees(arrets: Arret[]): string[] {
  return arrets.map((a) => a.zone).filter((z, i, all) => i === 0 || all[i - 1] !== z);
}

/** Donne le focus à `el` au clavier, pour que `:focus-visible` s'applique comme pour une personne. */
export async function focusAuClavier(page: Page, el: Locator, suivant: string, precedent: string) {
  await el.focus();
  await page.keyboard.press(precedent);
  await page.keyboard.press(suivant);
  await expect(el).toBeFocused();
}

/** Le focus est dans `zone`. */
export async function focusDans(zone: Locator): Promise<boolean> {
  return zone.evaluate((z) => z.contains(document.activeElement));
}

/** Description de l'élément qui a le focus, pour les messages d'erreur. */
export async function quiALeFocus(page: Page): Promise<string> {
  return page.evaluate(() => {
    const el = document.activeElement;
    if (!el || el === document.body) return "personne";
    return `${el.tagName.toLowerCase()} « ${el.getAttribute("aria-label") || (el.textContent ?? "").trim().slice(0, 40)} »`;
  });
}

/**
 * Listes mal formées (RGAA 9.3, WAI-ARIA) : un élément de liste hors d'une liste, une
 * liste vide, ou une liste qui contient autre chose que des éléments. Toute la page.
 */
export async function listesMalFormees(page: Page): Promise<string[]> {
  return page.evaluate(() => {
    const decrire = (e: Element) => {
      const classe = (e.getAttribute("class") ?? "").split(" ")[0];
      return `${e.tagName.toLowerCase()}${classe ? `.${classe}` : ""} « ${(e.textContent ?? "").trim().slice(0, 30)} »`;
    };
    const estListe = (e: Element | null) =>
      !!e && (e.getAttribute("role") === "list" || (!e.hasAttribute("role") && /^(UL|OL)$/.test(e.tagName)));
    const estElement = (e: Element) =>
      e.getAttribute("role") === "listitem" || (!e.hasAttribute("role") && e.tagName === "LI");
    const fautes: string[] = [];
    for (const item of document.querySelectorAll('[role="listitem"], li:not([role])')) {
      if (!estListe(item.parentElement)) fautes.push(`élément hors d'une liste : ${decrire(item)}`);
    }
    for (const liste of document.querySelectorAll('[role="list"], ul:not([role]), ol:not([role])')) {
      const enfants = [...liste.children].filter((e) => !/^(SCRIPT|TEMPLATE)$/.test(e.tagName));
      if (!enfants.length) fautes.push(`liste vide : ${decrire(liste)}`);
      for (const e of enfants) if (!estElement(e)) fautes.push(`dans une liste, autre chose qu'un élément : ${decrire(e)}`);
    }
    return fautes;
  });
}
