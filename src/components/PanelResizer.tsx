// Poignée du panneau de droite, sur le bureau (#344). À la souris, on fait glisser le
// bord gauche du panneau ; un double clic rend la largeur du départ. Au clavier, c'est
// un séparateur (motif « window splitter » de WAI-ARIA), dans l'ordre de Tab avant le
// titre du panneau : ← l'élargit et → le rétrécit, de 16 px (64 px avec Maj) ; Début et
// Fin vont à la plus petite et à la plus grande largeur. Le lecteur d'écran en dit la
// largeur en pixels. Sans glisser, deux boutons de l'en-tête font la même chose, de 64 px
// par clic (WCAG 2.2, critère 2.5.7). Bornes et mémoire : lib/panelwidth.ts.
//
// La liste des canaux a la même poignée, sur son bord droit (#1677) : → l'élargit et ← la
// rétrécit. Ses deux boutons sont dans « Apparence ». Bornes et mémoire : lib/sidewidth.ts.

import { useId, useLayoutEffect, useRef, useState, type KeyboardEvent, type RefObject } from "react";
import { IconChevronsLeft, IconChevronsRight } from "./icons";
import { setSideWidth, SIDE_MIN, sideDefault, useSideWidth } from "../lib/sidewidth";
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
    // La liste des canaux s'élargit (#1677) : le canal commence plus à droite.
    const main = el.parentElement?.querySelector(":scope > .main");
    const moved = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(measure);
    if (main) moved?.observe(main);
    return () => {
      window.removeEventListener("resize", measure);
      moved?.disconnect();
    };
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

export function PanelResizer(props: Props) {
  return (
    <Resizer
      {...props}
      edge="left"
      property="width"
      min={PANEL_MIN}
      initial={() => PANEL_DEFAULT}
      label="Largeur du panneau"
    />
  );
}

/** Poignée de la liste des canaux, sur son bord droit (#1677). */
export function SideResizer({ panel, controls }: Pick<Props, "panel" | "controls">) {
  const { width, max } = useSideWidth();
  return (
    <Resizer
      panel={panel}
      controls={controls}
      width={width}
      max={max}
      onChange={setSideWidth}
      edge="right"
      property="--side-width"
      min={SIDE_MIN}
      initial={sideDefault}
      label="Largeur de la liste des canaux"
    />
  );
}

interface ResizerProps extends Props {
  /** Bord du panneau qui porte la poignée : l'éloigner du panneau l'élargit. */
  edge: "left" | "right";
  /** Propriété CSS que le glissement change sur le panneau. */
  property: "width" | "--side-width";
  min: number;
  /** Largeur de départ, rendue par un double clic. */
  initial: () => number;
  label: string;
}

function Resizer({ panel, controls, width, max, onChange, edge, property, min, initial, label }: ResizerProps) {
  /** Glissement en cours : point de départ, largeur de départ, largeur atteinte. */
  const drag = useRef<{ x: number; from: number; to: number } | null>(null);

  const onKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    if (e.altKey || e.ctrlKey || e.metaKey) return;
    const step = e.shiftKey ? BIG_STEP : STEP;
    const next =
      e.key === (edge === "left" ? "ArrowLeft" : "ArrowRight")
        ? width + step
        : e.key === (edge === "left" ? "ArrowRight" : "ArrowLeft")
          ? width - step
          : e.key === "Home"
            ? min
            : e.key === "End"
              ? max
              : null;
    if (next === null) return;
    e.preventDefault();
    // Déjà à la borne : rien n'est choisi, comme pour un clic sans glisser (`end`).
    const fitted = Math.min(Math.max(next, min), max);
    if (fitted !== width) onChange(fitted);
  };

  const end = () => {
    const done = drag.current;
    if (!done) return;
    drag.current = null;
    document.documentElement.classList.remove("panel-resizing");
    // Un clic sans glisser ne choisit rien : la largeur affichée peut n'être que la borne
    // d'une fenêtre étroite, et prendrait la place de celle que l'on avait choisie.
    if (done.to !== done.from) onChange(done.to);
  };

  return (
    <div
      className={edge === "left" ? "rhs-resize" : "side-resize"}
      role="separator"
      aria-orientation="vertical"
      aria-controls={controls}
      aria-label={label}
      aria-valuemin={min}
      aria-valuemax={max}
      aria-valuenow={width}
      aria-valuetext={`${width} pixels`}
      tabIndex={0}
      title={`${label} : faire glisser, ou flèches ← et → ; double-clic pour revenir à la largeur de départ`}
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
        const moved = edge === "left" ? now.x - e.clientX : e.clientX - now.x;
        now.to = Math.round(Math.min(Math.max(now.from + moved, min), max));
        el.style.setProperty(property, `${now.to}px`);
      }}
      onPointerUp={end}
      onPointerCancel={end}
      onLostPointerCapture={end}
      onDoubleClick={() => onChange(initial())}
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

/** « Largeur de la liste des canaux », dans « Apparence » : sans glisser, de 64 px par clic (#1677). */
export function SideWidthSetting() {
  const { width, max } = useSideWidth();
  const id = useId();
  const wider = width < max;
  const narrower = width > SIDE_MIN;
  return (
    <fieldset className="choice-group" aria-describedby={id}>
      <legend className="label">Largeur de la liste des canaux</legend>
      <div className="side-width">
        <button
          type="button"
          className="btn btn-secondary btn-sm"
          aria-disabled={!narrower || undefined}
          onClick={() => narrower && setSideWidth(width - BIG_STEP)}
        >
          Rétrécir
        </button>
        <button
          type="button"
          className="btn btn-secondary btn-sm"
          aria-disabled={!wider || undefined}
          onClick={() => wider && setSideWidth(width + BIG_STEP)}
        >
          Élargir
        </button>
        <span role="status">{width} pixels</span>
      </div>
      <p className="field-hint" id={id}>
        Vous pouvez aussi faire glisser sa limite avec la conversation.
      </p>
    </fieldset>
  );
}
