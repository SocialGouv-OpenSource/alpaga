// Largeur de la liste des canaux, sur le bureau (#1677) : 264 px au départ, 232 px dans une
// fenêtre de 960 px ou moins ; une poignée sur son bord droit la change, et « Apparence »
// aussi. Elle est retenue sur cet ordinateur, d'un lancement à l'autre. Dans le tiroir des
// fenêtres très étroites (drawer.ts), elle ne s'applique pas : voir App.css.

import { useSyncExternalStore } from "react";

/** « Fils de discussion » et sa pastille tiennent encore sur une ligne. */
export const SIDE_MIN = 224;
/** Au-delà, même les noms longs sont entiers. */
const SIDE_CAP = 480;
/** Colonne des équipes, à gauche de la liste. */
const RAIL = 64;
/** Place laissée au canal, comme à côté du panneau de droite (panelwidth.ts). */
const MAIN_KEPT = 400;
/** Au-dessus de 1 180 px, le panneau de droite est à côté du canal : sa plus petite largeur. */
const PANEL_KEPT = 320;

const KEY = "alpaga.sideWidth";

/** Largeur choisie ; `null` : celle du départ. `undefined` : pas encore lue. */
let saved: number | null | undefined;
const listeners = new Set<() => void>();

function chosen(): number | null {
  if (saved === undefined) {
    try {
      const value = Number(localStorage.getItem(KEY));
      saved = Number.isFinite(value) && value >= SIDE_MIN ? Math.round(value) : null;
    } catch {
      saved = null;
    }
  }
  return saved;
}

/** Largeur de départ, selon la fenêtre : les mêmes que dans Navigation.css et App.css. */
export const sideDefault = () => (window.innerWidth <= 960 ? 232 : 264);

/**
 * Largeur la plus grande dans la fenêtre telle qu'elle est. La place du panneau de droite est
 * gardée même fermé : l'ouvrir ne change pas la liste.
 */
export function sideMax(): number {
  const beside = window.innerWidth > 1180 ? PANEL_KEPT : 0;
  const room = Math.floor(window.innerWidth) - RAIL - MAIN_KEPT - beside;
  return Math.max(sideDefault(), Math.min(SIDE_CAP, room));
}

/** Largeur à afficher : celle choisie, ramenée dans les bornes du moment. */
export const sideWidth = () => Math.min(Math.max(chosen() ?? sideDefault(), SIDE_MIN), sideMax());

/** Retient la largeur choisie ; celle du départ n'est pas écrite. */
export function setSideWidth(width: number) {
  const fitted = Math.round(Math.min(Math.max(width, SIDE_MIN), sideMax()));
  saved = fitted === sideDefault() ? null : fitted;
  try {
    if (saved === null) localStorage.removeItem(KEY);
    else localStorage.setItem(KEY, String(saved));
  } catch {
    // Stockage local indisponible : la largeur vaut jusqu'à la fermeture.
  }
  listeners.forEach((listener) => listener());
}

function subscribe(listener: () => void) {
  listeners.add(listener);
  window.addEventListener("resize", listener);
  return () => {
    listeners.delete(listener);
    window.removeEventListener("resize", listener);
  };
}

/** Largeur affichée et sa borne, qui suivent la fenêtre et les réglages. */
export const useSideWidth = () => ({
  width: useSyncExternalStore(subscribe, sideWidth),
  max: useSyncExternalStore(subscribe, sideMax),
});
