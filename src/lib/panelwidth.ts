// Largeur du panneau de droite, sur le bureau (#344) : fil, recherche, mentions,
// messages enregistrés, membres. 440 px au départ ; une poignée sur son bord gauche la
// change à la souris ou au clavier, de 320 px à ce qui laisse au canal sa place. Elle
// est retenue sur cet ordinateur, d'un lancement à l'autre.

export const PANEL_DEFAULT = 440;
export const PANEL_MIN = 320;
/** Au-delà, un panneau n'a plus rien à gagner, même sur un grand écran. */
const PANEL_CAP = 960;
/** Place laissée au canal à côté du panneau. */
const MAIN_KEPT = 400;
/** Fenêtre de 1 180 px ou moins : le panneau passe par-dessus le canal, dont il laisse voir le bord. */
const MAIN_KEPT_UNDER = 48;

const KEY = "alpaga.panelWidth";

let saved: number | null = null;

/** Largeur choisie, ou celle du départ. */
export function savedPanelWidth(): number {
  if (saved === null) {
    try {
      const value = Number(localStorage.getItem(KEY));
      saved = Number.isFinite(value) && value >= PANEL_MIN ? Math.round(value) : PANEL_DEFAULT;
    } catch {
      saved = PANEL_DEFAULT;
    }
  }
  return saved;
}

/** Retient la largeur choisie ; celle du départ n'est pas écrite. */
export function savePanelWidth(width: number) {
  saved = Math.round(width);
  try {
    if (saved === PANEL_DEFAULT) localStorage.removeItem(KEY);
    else localStorage.setItem(KEY, String(saved));
  } catch {
    // Stockage local indisponible : la largeur vaut jusqu'à la fermeture.
  }
}

/** Largeur la plus grande que le panneau `aside` peut prendre dans la fenêtre telle qu'elle est. */
export function panelMax(aside: HTMLElement): number {
  const app = aside.parentElement;
  const main = app?.querySelector<HTMLElement>(":scope > .main");
  if (!app || !main) return PANEL_CAP;
  const over = getComputedStyle(aside).position === "absolute";
  const room = app.getBoundingClientRect().right - main.getBoundingClientRect().left;
  return Math.max(PANEL_MIN, Math.min(PANEL_CAP, Math.floor(room - (over ? MAIN_KEPT_UNDER : MAIN_KEPT))));
}

export const clampPanel = (width: number, max: number) => Math.round(Math.min(Math.max(width, PANEL_MIN), max));
