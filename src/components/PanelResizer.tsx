// Poignée du panneau de droite, sur le bureau (#344). À la souris, on fait glisser le
// bord gauche du panneau ; un double clic rend la largeur du départ. Au clavier, c'est
// un séparateur (motif « window splitter » de WAI-ARIA), dans l'ordre de Tab avant le
// titre du panneau : ← l'élargit et → le rétrécit, de 16 px (64 px avec Maj) ; Début et
// Fin vont à la plus petite et à la plus grande largeur. Le lecteur d'écran en dit la
// largeur en pixels. Sans glisser, deux boutons de l'en-tête font la même chose, de 64 px
// par clic (WCAG 2.2, critère 2.5.7). Bornes et mémoire : lib/panelwidth.ts.

import { useLayoutEffect, useRef, useState, type KeyboardEvent, type RefObject } from "react";
import { IconChevronsLeft, IconChevronsRight } from "./icons";
import {
  clampPanel,
  PANEL_DEFAULT,
  PANEL_MIN,
  panelMax,
  savedPanelWidth,
  savePanelWidth,
} from "../lib/panelwidth";

/** Largeur du panneau `panel` : celle à afficher, sa borne du moment, et de quoi la changer. */
export function usePanelWidth(panel: RefObject<HTMLElement | null>) {
  const [width, setWidth] = useState(savedPanelWidth);
  const [max, setMax] = useState(PANEL_DEFAULT);
  // Avant l'affichage, puis à chaque changement de taille de la fenêtre.
  useLayoutEffect(() => {
    const el = panel.current;
    if (!el) return;
    const measure = () => setMax(panelMax(el));
    measure();
    window.addEventListener("resize", measure);
    return () => window.removeEventListener("resize", measure);
  }, [panel]);
  const change = (next: number) => {
    const fitted = clampPanel(next, max);
    setWidth(fitted);
    savePanelWidth(fitted);
  };
  return { width: clampPanel(width, max), max, change };
}

const STEP = 16;
const BIG_STEP = 64;

interface Props {
  panel: RefObject<HTMLElement | null>;
  /** `id` du panneau, que la poignée règle. */
  controls: string;
  width: number;
  max: number;
  onChange: (width: number) => void;
}

export function PanelResizer({ panel, controls, width, max, onChange }: Props) {
  /** Glissement en cours : point de départ, largeur de départ, largeur atteinte. */
  const drag = useRef<{ x: number; from: number; to: number } | null>(null);

  const onKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    if (e.altKey || e.ctrlKey || e.metaKey) return;
    const step = e.shiftKey ? BIG_STEP : STEP;
    const next =
      e.key === "ArrowLeft"
        ? width + step
        : e.key === "ArrowRight"
          ? width - step
          : e.key === "Home"
            ? PANEL_MIN
            : e.key === "End"
              ? max
              : null;
    if (next === null) return;
    e.preventDefault();
    onChange(next);
  };

  const end = () => {
    const done = drag.current;
    if (!done) return;
    drag.current = null;
    document.documentElement.classList.remove("panel-resizing");
    onChange(done.to);
  };

  return (
    <div
      className="rhs-resize"
      role="separator"
      aria-orientation="vertical"
      aria-controls={controls}
      aria-label="Largeur du panneau"
      aria-valuemin={PANEL_MIN}
      aria-valuemax={max}
      aria-valuenow={width}
      aria-valuetext={`${width} pixels`}
      tabIndex={0}
      title="Largeur du panneau : faire glisser, ou flèches ← et → ; double-clic pour revenir à la largeur de départ"
      onKeyDown={onKeyDown}
      onPointerDown={(e) => {
        if (e.button !== 0) return;
        // Pas de sélection de texte pendant le glissement.
        e.preventDefault();
        e.currentTarget.setPointerCapture(e.pointerId);
        drag.current = { x: e.clientX, from: width, to: width };
        document.documentElement.classList.add("panel-resizing");
      }}
      onPointerMove={(e) => {
        const now = drag.current;
        const el = panel.current;
        if (!now || !el) return;
        // Pendant le glissement, la largeur change sans nouveau rendu ; elle est retenue à la fin.
        now.to = clampPanel(now.from + now.x - e.clientX, max);
        el.style.width = `${now.to}px`;
      }}
      onPointerUp={end}
      onPointerCancel={end}
      onLostPointerCapture={end}
      onDoubleClick={() => onChange(PANEL_DEFAULT)}
    />
  );
}

/**
 * « Élargir le panneau » et « Rétrécir le panneau », dans son en-tête : sa largeur se règle
 * d'un clic, sans glisser (WCAG 2.2, critère 2.5.7). Aux bornes, le bouton est inactif mais
 * garde le focus (`aria-disabled`).
 */
export function PanelWidthButtons({ controls, width, max, onChange }: Omit<Props, "panel">) {
  const wider = width < max;
  const narrower = width > PANEL_MIN;
  return (
    <>
      <button
        type="button"
        className="icon-btn"
        aria-label="Élargir le panneau"
        title="Élargir le panneau"
        aria-controls={controls}
        aria-disabled={!wider || undefined}
        onClick={() => wider && onChange(width + BIG_STEP)}
      >
        <IconChevronsLeft />
      </button>
      <button
        type="button"
        className="icon-btn"
        aria-label="Rétrécir le panneau"
        title="Rétrécir le panneau"
        aria-controls={controls}
        aria-disabled={!narrower || undefined}
        onClick={() => narrower && onChange(width - BIG_STEP)}
      >
        <IconChevronsRight />
      </button>
    </>
  );
}
