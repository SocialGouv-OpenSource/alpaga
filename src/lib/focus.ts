// Clavier (RGAA, thème 12) : où va le focus quand une fenêtre ou le panneau de
// droite s'ouvre et se ferme. Une fenêtre garde le focus (Tab boucle dedans) ;
// en se fermant, elle le rend à ce qui l'avait avant, comme le panneau de droite.

import { IS_MOBILE } from "../mobile/platform";
import { useEffect, useLayoutEffect, useRef, type RefObject } from "react";
import { closeDrawer, drawerOpen, isNarrow, openDrawer } from "./drawer";

const FOCUSABLE = [
  "a[href]",
  "button:not([disabled])",
  'input:not([disabled]):not([type="hidden"])',
  "select:not([disabled])",
  "textarea:not([disabled])",
  '[tabindex]:not([tabindex="-1"])',
].join(", ");

/** Contrôles que Tab atteint dans `root`, dans l'ordre du document. */
export function focusables(root: ParentNode): HTMLElement[] {
  return [...root.querySelectorAll<HTMLElement>(FOCUSABLE)].filter((el) => {
    if (el.tabIndex < 0 || el.getClientRects().length === 0 || getComputedStyle(el).visibility === "hidden") {
      return false;
    }
    // D'un groupe de boutons radio, Tab n'atteint que celui qui est coché.
    if (el instanceof HTMLInputElement && el.type === "radio" && !el.checked && el.name) {
      return !root.querySelector(`input[type="radio"][name="${CSS.escape(el.name)}"]:checked`);
    }
    return true;
  });
}

/**
 * Donne le focus au contrôle qui suit `el` dans l'ordre de Tab, sans compter ce
 * qu'il y a dans `skip` (le menu qui se ferme). Sans suite, le focus reste sur `el`.
 */
export function focusAfter(el: HTMLElement, skip?: Element | null) {
  const order = focusables(document).filter((x) => !skip?.contains(x));
  const at = order.indexOf(el);
  (at < 0 ? el : (order[at + 1] ?? el)).focus();
}

/**
 * Juste avant de retirer une entrée d'une liste (brouillon, rappel, enregistré)
 * avec son bouton `el` : le focus passe à l'entrée suivante, sinon à la
 * précédente, sinon au titre du panneau. Sans cela, il tomberait sur la page
 * avec le bouton retiré (RGAA 12.8).
 */
export function focusBeforeRemoval(el: HTMLElement) {
  (nearestRow(el) ?? el.closest(".rhs")?.querySelector<HTMLElement>(".rhs-title"))?.focus();
}

/**
 * La même chose quand les boutons de la liste envoient ou suppriment (#1982) : le focus va à
 * l'entrée voisine elle-même (`tabIndex={-1}`), jamais à l'un de ses boutons. Un second Entrée,
 * par élan, ne fait alors rien, et le lecteur d'écran lit l'entrée où l'on arrive.
 */
export function focusEntryBeforeRemoval(el: HTMLElement) {
  (nearestEntry(el) ?? el.closest(".rhs")?.querySelector<HTMLElement>(".rhs-title"))?.focus();
}

/** L'entrée de liste qui suit celle de `el` ; à défaut, celle qui la précède. */
function nearestEntry(el: HTMLElement): HTMLElement | null {
  const item = el.closest<HTMLElement>('[role="listitem"], li');
  return (item?.nextElementSibling ?? item?.previousElementSibling ?? null) as HTMLElement | null;
}

/** Le bouton de l'entrée de liste qui suit celle de `el` ; à défaut, de celle qui la précède. */
export function nearestRow(el: HTMLElement): HTMLElement | null {
  return nearestEntry(el)?.querySelector<HTMLElement>("button") ?? null;
}

/** Le focus n'est plus nulle part : l'élément qui l'avait vient de disparaître. */
export function focusIsLost() {
  const active = document.activeElement;
  return !active || active === document.body;
}

type Place = Element | null | undefined | (() => Element | null);

/** Les places laissées par un élément parti : une fenêtre ouverte depuis lui y rend le focus (#2081). */
const heirs = new WeakMap<Element, Place[]>();

/** L'élément, ou la première de ses places encore là s'il a quitté la page. */
function presentOr(el: HTMLElement | null): HTMLElement | null {
  if (!el || el.isConnected) return el;
  const place = heirs.get(el)?.map((x) => (typeof x === "function" ? x() : x)).find((x) => x?.isConnected);
  return place instanceof HTMLElement ? place : null;
}

/**
 * Quand l'élément de `ref` quitte la page avec le focus (#1959), celui-ci passe à la première
 * des `places` encore là. Qu'on l'ait retiré soi-même ou qu'un autre l'ait fait, d'ailleurs ;
 * rien ne bouge si le focus était ailleurs. `places` lit la page juste avant le retrait ; une
 * fonction parmi les places la lit juste après, pour un élément qui a seulement changé d'endroit.
 */
export function useFocusHandoff(
  ref: RefObject<HTMLElement | null>,
  places: (el: HTMLElement) => Place[],
) {
  useLayoutEffect(() => {
    const el = ref.current;
    return () => {
      if (!el) return;
      const hadFocus = el.contains(document.activeElement);
      // Ailleurs, le focus ne lui reviendra que par la fenêtre ouverte depuis lui.
      if (!hadFocus && el !== outsideDialogs && el !== outsideMenus) return;
      heirs.set(el, places(el));
      if (!hadFocus) return;
      // La page finit de changer d'abord.
      queueMicrotask(() => {
        if (focusIsLost()) presentOr(el)?.focus({ preventScroll: true });
      });
    };
  }, [ref, places]);
}

/** Les voisins de `el` parmi les `selector` de la même rangée, ou de `within` : le suivant, puis le précédent. */
export function neighbours(el: HTMLElement, selector: string, within: Element | null = el.parentElement): (Element | undefined)[] {
  const all = [...(within?.querySelectorAll(selector) ?? [])];
  const at = all.indexOf(el);
  return at < 0 ? [] : [all[at + 1], all[at - 1]];
}

// Derniers éléments qui ont eu le focus : hors des fenêtres ; hors des menus
// aussi (un menu se ferme quand on y choisit une action) ; hors du panneau de
// droite enfin. C'est là que le focus revient quand une fenêtre ou le panneau se
// ferme : au bouton qui les a ouverts, au clavier, ou à la zone de saisie.
let outsideDialogs: HTMLElement | null = null;
let outsideMenus: HTMLElement | null = null;
let outsidePanel: HTMLElement | null = null;

function remember(el: EventTarget | null | undefined) {
  if (!(el instanceof HTMLElement) || el.closest('[aria-modal="true"]')) return;
  outsideDialogs = el;
  if (el.closest('[role="menu"]')) return;
  outsideMenus = el;
  if (!el.closest(".rhs")) outsidePanel = el;
}

/**
 * Le bouton ou le lien touché compte comme s'il avait pris le focus (#2081) : sur iPhone, le
 * toucher ne le lui donne pas, et la fenêtre qu'il ouvre rendait le focus ailleurs.
 */
export function rememberTouched(at: EventTarget | null) {
  if (at instanceof Element) remember(at.closest(FOCUSABLE));
}

if (typeof document !== "undefined") {
  document.addEventListener("focusin", (e) => remember(e.target));
  // Avant le gestionnaire du bouton, qui ouvre la fenêtre. `isTrusted` : un vrai toucher, pas le
  // `click()` par lequel l'app ouvre un sélecteur de fichier.
  if (IS_MOBILE) document.addEventListener("click", (e) => e.isTrusted && rememberTouched(e.target), true);
}

/** Zone de saisie du canal ouvert ; à défaut, le premier contrôle du contenu. */
export function focusComposer() {
  // Tiroir ouvert (fenêtre très étroite) : le contenu n'est plus inerte qu'au rendu suivant.
  if (drawerOpen()) {
    closeDrawer();
    setTimeout(focusComposer);
    return;
  }
  const main = document.querySelector<HTMLElement>("main");
  if (!main) return;
  (main.querySelector<HTMLElement>(".composer[data-draft] textarea") ?? focusables(main)[0])?.focus();
}

/**
 * Zone de saisie du panneau de droite, dès qu'elle s'affiche (une seconde au plus) : la
 * réponse au dernier message (Maj+↑, #740) s'écrit tout de suite, comme dans Mattermost.
 */
export function focusPanelComposer(tries = 20) {
  const field = document.querySelector<HTMLElement>(".rhs .composer textarea");
  if (field) field.focus();
  else if (tries > 0) setTimeout(() => focusPanelComposer(tries - 1), 50);
}

/** Canal ouvert dans la colonne de gauche ; à défaut, le premier canal. */
export function focusChannelList() {
  // Fenêtre très étroite : la colonne est un tiroir fermé, qui prend le focus en s'ouvrant.
  if (isNarrow() && !drawerOpen()) return openDrawer();
  const side = document.querySelector<HTMLElement>(".side");
  if (!side) return;
  (side.querySelector<HTMLElement>('[aria-current="page"]') ?? side.querySelector<HTMLElement>(".srow"))?.focus();
}

/**
 * Le bouton qui a ouvert la fenêtre en cours vient de disparaître : en se fermant, elle rendra
 * le focus à `el`, pas à la zone de saisie (#1917).
 */
export function returnFocusTo(el: HTMLElement) {
  if (!outsideMenus?.isConnected) outsideMenus = el;
}

/** Le prochain retour du focus se fera sans l’anneau du clavier : voir `returnFocusQuietly`. */
let quietReturn = false;

/**
 * Après une frappe, le navigateur montre l’anneau du clavier (:focus-visible) sur le focus
 * suivant, même posé par script. Un choix au doigt qui ferme une fenêtre après une recherche
 * (sélecteur d’emoji d’une feuille, #299) rend donc le focus sans cet anneau.
 */
export function returnFocusQuietly() {
  quietReturn = true;
}

/**
 * Focus sans l’anneau du clavier. L’option `focusVisible` suffit dans WebKit (iOS) et les
 * Chromium récents ; une WebView d’Android plus ancienne l’ignore (Chrome 133, #304). La
 * classe `quiet-focus` efface alors l’anneau, jusqu’à la prochaine touche du clavier.
 */
function focusQuietly(el: HTMLElement) {
  el.focus({ focusVisible: false, preventScroll: true } as FocusOptions);
  if (!el.matches(":focus-visible")) return;
  el.classList.add("quiet-focus");
  const done = () => {
    el.classList.remove("quiet-focus");
    document.removeEventListener("keydown", done, true);
    el.removeEventListener("blur", done);
  };
  document.addEventListener("keydown", done, true);
  el.addEventListener("blur", done);
}

/**
 * Le focus s'est perdu (l'élément qui l'avait a disparu) : il revient au premier élément encore là.
 * Sans défilement : la liste des canaux remontait jusqu'au bouton qui avait ouvert le volet
 * (#1417). Tab repart de ce bouton, et le navigateur le montre alors.
 */
function giveBack(...candidates: (HTMLElement | null)[]) {
  const quiet = quietReturn;
  quietReturn = false;
  const active = document.activeElement;
  if (active && active !== document.body) return;
  const target = candidates.map(presentOr).find((el) => el?.isConnected && el.getClientRects().length > 0);
  // Au doigt, rendre le focus à un champ de texte ouvrirait le clavier sans qu'on l'ait demandé.
  if (IS_MOBILE && target?.matches("textarea, input, [contenteditable]")) return;
  if (target && quiet) focusQuietly(target);
  else if (target) target.focus({ preventScroll: true });
  else focusComposer();
}

/**
 * Fenêtre modale : le focus y entre à l'ouverture (s'il n'y est pas déjà, par
 * autoFocus), Tab et Maj+Tab bouclent dedans, et à la fermeture il revient à ce
 * qui l'avait avant. Échap ferme la fenêtre : raccourci global de App sur le
 * bureau, `onEscape` ailleurs (feuilles du téléphone).
 */
export function useDialogFocus(ref: RefObject<HTMLElement | null>, onEscape?: () => void) {
  const escape = useRef(onEscape);
  escape.current = onEscape;
  useEffect(() => {
    const shell = ref.current;
    if (!shell) return;
    if (!shell.contains(document.activeElement)) (focusables(shell)[0] ?? shell).focus();
    const onKey = (e: KeyboardEvent) => {
      if (e.defaultPrevented) return;
      if (e.key === "Escape" && escape.current) {
        e.preventDefault();
        escape.current();
        return;
      }
      if (e.key !== "Tab" || e.ctrlKey || e.metaKey) return;
      const active = document.activeElement;
      // Une autre fenêtre, par-dessus ou dedans, a le focus : c'est elle qui le garde.
      const modal = active?.closest('[aria-modal="true"]');
      if (modal && modal !== shell) return;
      // Chaque Tab passe par ici, pas seulement au bord de la fenêtre. Sur Mac, quand le
      // réglage « Navigation au clavier » est coupé, WebKit ne va que de champ de texte en
      // champ de texte : depuis le dernier, il faisait sortir de la fenêtre (#172).
      e.preventDefault();
      const items = focusables(shell);
      const n = items.length;
      if (n === 0) return shell.focus();
      const at = items.indexOf(active as HTMLElement);
      let next: number;
      if (at >= 0) next = e.shiftKey ? (at - 1 + n) % n : (at + 1) % n;
      else if (active && active !== shell && shell.contains(active)) {
        // Le focus est sur un élément que Tab n'atteint pas (tabindex -1) : on repart de sa place.
        const after = items.findIndex((el) => active.compareDocumentPosition(el) & Node.DOCUMENT_POSITION_FOLLOWING);
        next = e.shiftKey ? ((after < 0 ? n : after) - 1 + n) % n : Math.max(after, 0);
      } else next = e.shiftKey ? n - 1 : 0;
      items[next].focus();
    };
    document.addEventListener("keydown", onKey);
    // Le contenu change (étape suivante, « Ranger dans… ») et le bouton qui avait
    // le focus disparaît : le focus reste dans la fenêtre au lieu de se perdre.
    const keep = new MutationObserver(() => {
      const active = document.activeElement;
      if (!active || active === document.body) (focusables(shell)[0] ?? shell).focus();
    });
    keep.observe(shell, { childList: true, subtree: true });
    return () => {
      keep.disconnect();
      document.removeEventListener("keydown", onKey);
      giveBack(outsideDialogs, outsideMenus);
    };
  }, [ref]);
}

/** Fin d'une modification sur place : le focus revient à la zone de saisie du bas. */
export const backToComposer = (key: string) =>
  requestAnimationFrame(() =>
    document.querySelector<HTMLTextAreaElement>(`.composer[data-draft="${CSS.escape(key)}"] textarea`)?.focus(),
  );

/**
 * Panneau de droite : à l'ouverture, le focus y entre (champ qui le prend de
 * lui-même, sinon le titre) ; à la fermeture, il revient à ce qui l'avait avant.
 * `key` change avec le contenu du panneau ; `null` quand il est fermé.
 */
export function usePanelFocus(key: string | null) {
  const open = useRef(false);
  useEffect(() => {
    if (key) {
      open.current = true;
      const panel = document.querySelector<HTMLElement>(".rhs");
      if (panel && !panel.contains(document.activeElement)) panel.querySelector<HTMLElement>(".rhs-title")?.focus();
    } else if (open.current) {
      open.current = false;
      giveBack(outsidePanel, outsideMenus);
    }
  }, [key]);
  // Sur le téléphone, le panneau est une couche qui disparaît avec son contenu :
  // le focus revient aussi quand il se démonte.
  useEffect(
    () => () => {
      if (!open.current) return;
      open.current = false;
      giveBack(outsidePanel, outsideMenus);
    },
    [],
  );
}
