// Liste des messages au clavier, sur le bureau (#133, RGAA 12.8) : un seul arrêt de
// Tab pour toute la liste, celui du message choisi (le dernier, tant qu'on n'en a pas
// choisi d'autre). ↑ et ↓ passent d'un message à l'autre, Début et Fin vont au premier
// et au dernier message chargés. Tab entre dans le message choisi (liens, réactions,
// barre d'actions), puis sort de la liste ; Maj+Tab, depuis la suite (zone de saisie),
// revient sur le message, pas sur son dernier contrôle. Les contrôles des autres
// messages restent hors de l'ordre de Tab. Échap revient à la zone de saisie. Si la barre d'actions du
// message est affichée sans avoir le focus, il la masque d'abord, sans bouger le focus :
// elle recouvre la fin de sa première ligne (RGAA 10.13, hoverbar.ts).
//
// Les messages sont les `.msg[data-id]` de la zone défilante : le canal, ou le fil du
// panneau de droite, message racine compris. Leur `tabindex` est tenu ici, dans le DOM,
// et suit les messages qui arrivent ou changent. React ne fixe que `tabIndex={-1}`.

import { useEffect, type KeyboardEvent, type RefObject } from "react";
import { IS_MOBILE } from "../mobile/platform";

const MESSAGE = ".msg[data-id]";
const CONTROLS = "a[href], button, input, select, textarea, [tabindex]";
/** Valeur d'origine du `tabindex` d'un contrôle sorti de l'ordre de Tab ("" : aucune). */
const PARKED = "data-tabindex";

function park(el: HTMLElement) {
  if (!el.hasAttribute(PARKED)) el.setAttribute(PARKED, el.getAttribute("tabindex") ?? "");
  el.tabIndex = -1;
}

function unpark(el: HTMLElement) {
  const before = el.getAttribute(PARKED);
  if (before === null) return;
  el.removeAttribute(PARKED);
  if (before === "") el.removeAttribute("tabindex");
  else el.setAttribute("tabindex", before);
}

const messagesOf = (root: HTMLElement) => [...root.querySelectorAll<HTMLElement>(MESSAGE)];

/** La touche qui déplace le focus est Maj+Tab : on arrive dans la liste par sa fin. */
let backwards = false;
if (typeof document !== "undefined") {
  document.addEventListener(
    "keydown",
    (e) => {
      if (e.key !== "Tab") return;
      backwards = e.shiftKey;
      setTimeout(() => (backwards = false));
    },
    true,
  );
}

/** Messages choisis, par zone défilante : la liste s'en souvient quand le focus la quitte. */
const chosen = new WeakMap<HTMLElement, string>();

/** Le message choisi de la liste ; à défaut, le dernier. */
function current(root: HTMLElement): HTMLElement | null {
  const all = messagesOf(root);
  return all.find((msg) => msg.dataset.id === chosen.get(root)) ?? all[all.length - 1] ?? null;
}

/** Un seul arrêt de Tab : le message choisi ; ses contrôles, et pas ceux des autres. */
function arrange(root: HTMLElement) {
  const on = current(root);
  for (const msg of messagesOf(root)) {
    msg.tabIndex = msg === on ? 0 : -1;
    for (const el of msg.querySelectorAll<HTMLElement>(CONTROLS)) {
      if (msg === on) unpark(el);
      else park(el);
    }
  }
}

/**
 * Le jour collé en haut de la liste (#954) ne cache pas ce qui prend le focus (WCAG 2.4.11).
 * Chromium s'arrête sous lui grâce à `scroll-padding-top` ; WebKit l'ignore quand le focus
 * fait défiler : la liste remonte alors juste ce qu'il faut.
 */
function uncover(root: HTMLElement, el: HTMLElement) {
  const top = root.getBoundingClientRect().top;
  let covered = top;
  for (const day of root.querySelectorAll<HTMLElement>(".day")) {
    const box = day.getBoundingClientRect();
    if (box.top <= top + 1) covered = Math.max(covered, box.bottom);
  }
  const gap = covered - el.getBoundingClientRect().top;
  if (gap > 0) root.scrollBy({ top: -(gap + 4) });
}

/** Tient l'ordre de Tab de la liste `ref` (bureau seulement). */
export function useMessageList(ref: RefObject<HTMLElement | null>) {
  useEffect(() => {
    const root = ref.current;
    if (IS_MOBILE || !root) return;
    let frame = 0;
    arrange(root);
    // Messages qui arrivent, réactions, menus : la liste se remet en ordre à l'image suivante.
    const observer = new MutationObserver(() => {
      if (!frame) frame = requestAnimationFrame(() => ((frame = 0), arrange(root)));
    });
    observer.observe(root, { childList: true, subtree: true });
    // Un message qui prend le focus (au clavier ou à la souris, lui ou un de ses contrôles) devient le choisi.
    const onFocusIn = (e: FocusEvent) => {
      const msg = e.target instanceof Element ? e.target.closest<HTMLElement>(MESSAGE) : null;
      if (!msg?.dataset.id) return;
      uncover(root, e.target as HTMLElement);
      const from = e.relatedTarget instanceof Node ? e.relatedTarget : null;
      if (backwards && e.target !== msg && !(from && msg.contains(from))) {
        msg.focus();
        return;
      }
      if (chosen.get(root) === msg.dataset.id) return;
      chosen.set(root, msg.dataset.id);
      arrange(root);
    };
    root.addEventListener("focusin", onFocusIn);
    return () => {
      observer.disconnect();
      cancelAnimationFrame(frame);
      root.removeEventListener("focusin", onFocusIn);
    };
  }, [ref]);
}

/**
 * La barre d'actions du message se voit sans avoir le focus de `target` : Échap la masque
 * d'abord (hoverbar.ts), comme les styles la montrent (survol, focus au clavier).
 */
function barToHide(msg: HTMLElement, target: Element): boolean {
  const bar = msg.querySelector(":scope > .acts");
  return (
    !!bar &&
    !bar.contains(target) &&
    !msg.hasAttribute("data-acts-off") &&
    !msg.matches(".menu-open, .editing") &&
    msg.matches(":hover, :focus-visible, :focus-within:not(:focus)")
  );
}

const MOVES = new Set(["ArrowUp", "ArrowDown", "Home", "End"]);

/**
 * Touches de la liste, à poser sur la zone défilante (`onKeyDown` de React : les menus,
 * le sélecteur d'emoji et la modification en cours prennent Échap avant elle).
 */
export function onMessageListKey(e: KeyboardEvent<HTMLElement>) {
  if (IS_MOBILE || e.defaultPrevented || e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return;
  const root = e.currentTarget;
  const target = e.target as HTMLElement;
  const msg = target.closest<HTMLElement>(MESSAGE);
  if (!msg || !root.contains(msg)) return;
  if (e.key === "Escape") {
    if (barToHide(msg, target)) return;
    const composer = root.parentElement?.querySelector<HTMLElement>(".composer[data-draft] textarea");
    if (!composer) return;
    e.preventDefault();
    composer.focus();
    return;
  }
  // Les flèches d'un contrôle (zone de saisie d'une modification…) restent les siennes.
  if (target !== msg || !MOVES.has(e.key)) return;
  e.preventDefault();
  const all = messagesOf(root);
  const at = all.indexOf(msg);
  const next =
    e.key === "ArrowUp" ? all[at - 1] : e.key === "ArrowDown" ? all[at + 1] : e.key === "Home" ? all[0] : all[all.length - 1];
  next?.focus();
}
