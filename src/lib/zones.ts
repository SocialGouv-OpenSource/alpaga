// F6 et Maj F6 (#1921) : passer d'une zone de la fenêtre à l'autre, comme dans les apps de Windows.
// Les zones, dans l'ordre de l'écran : équipes, canaux, messages (ou la vue qui les remplace),
// zone de saisie, panneau de droite. Une zone absente, cachée ou sans rien à atteindre est sautée.
// Chacune reprend le focus là où il était, sinon à son élément courant.

import { focusables } from "./focus";

interface Zone {
  /** Sélecteurs, par ordre de préférence. */
  at: string[];
  /** Son élément courant ; à défaut, le premier que Tab atteint. */
  current: (root: HTMLElement) => HTMLElement | null | undefined;
}

const first = (selector: string) => (root: HTMLElement) => root.querySelector<HTMLElement>(selector);

const ZONES: Zone[] = [
  { at: [".rail"], current: first('[aria-pressed="true"]') },
  { at: [".side"], current: first('[data-stop]:not([tabindex="-1"])') },
  {
    at: [".main .scroller", ".main"],
    // Le message choisi n'est désigné qu'à l'image qui suit l'arrivée des messages
    // (messagelist.ts) : d'ici là, c'est le dernier.
    current: (root) =>
      first('.msg[tabindex="0"]')(root) ?? [...root.querySelectorAll<HTMLElement>(".msg[data-id]")].pop(),
  },
  { at: [".main .composer-wrap"], current: first(".composer[data-draft] textarea") },
  { at: [".rhs"], current: first(".rhs-title") },
];

/** Le dernier élément qui a eu le focus, par zone. */
const last = new Map<Zone, HTMLElement>();

/** Les zones à l'écran, dans l'ordre. */
function shown(): { zone: Zone; root: HTMLElement }[] {
  return ZONES.flatMap((zone) => {
    const root = zone.at.map((s) => document.querySelector<HTMLElement>(s)).find((el) => el !== null);
    return root && !root.closest("[inert]") && focusables(root).length > 0 ? [{ zone, root }] : [];
  });
}

if (typeof document !== "undefined") {
  document.addEventListener("focusin", (e) => {
    const el = e.target;
    if (!(el instanceof HTMLElement) || el.closest('[role="menu"], [role="dialog"]')) return;
    // La zone la plus précise : sans liste de messages, celle du milieu contient la zone de saisie.
    const zone = [...ZONES].reverse().find((z) => z.at.some((s) => el.closest(s)));
    if (zone) last.set(zone, el);
  });
}

/** Le focus passe à la zone suivante (`1`) ou précédente (`-1`), en bouclant. Faux s'il ne bouge pas. */
export function stepZone(step: 1 | -1): boolean {
  const active = document.activeElement;
  // Une fenêtre garde le focus, un menu aussi : Échap les ferme d'abord.
  if (document.querySelector('[aria-modal="true"]') || active?.closest('[role="menu"], [role="dialog"]')) return false;
  const zones = shown();
  if (zones.length === 0) return false;
  const inside = zones.map(({ root }) => root.contains(active)).lastIndexOf(true);
  let to: number;
  if (inside >= 0) to = inside + step;
  else if (!active || active === document.body) to = step > 0 ? 0 : -1;
  else {
    // Hors des zones (en-tête du canal, barre du haut) : on repart de sa place à l'écran.
    const after = zones.findIndex(({ root }) => active.compareDocumentPosition(root) & Node.DOCUMENT_POSITION_FOLLOWING);
    to = after < 0 ? (step > 0 ? 0 : -1) : step > 0 ? after : after - 1;
  }
  const { zone, root } = zones[(to + zones.length) % zones.length];
  const order = focusables(root);
  const before = last.get(zone);
  const target = before && order.includes(before) ? before : (zone.current(root) ?? order[0]);
  target.focus();
  return true;
}
