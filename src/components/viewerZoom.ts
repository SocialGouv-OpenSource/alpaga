// Image en grand au bureau (#781) : zoomer avec les boutons, les touches + − 0, un double
// clic ou en pinçant le pavé tactile, puis déplacer l’image zoomée, en la faisant glisser ou
// avec les flèches (#882). Chaque cran venu des boutons, des touches ou d’un double clic
// annonce le niveau (#883, WCAG 4.1.3) ; le pincement, suite continue de pas, et le
// déplacement n’annoncent rien. Les calculs sont ceux du téléphone (src/mobile/zoom.ts) ; la
// vue passe à la feuille de style par --zoom, --zoom-x et --zoom-y, comme au doigt.

import { useEffect, useRef, type RefObject } from "react";
import { announce } from "../lib/store";
import { clampView, doubleTap, FIT, zoomTo, type Frame, type Point, type View } from "../mobile/zoom";

/** Un cran des boutons et des touches + et −. */
export const ZOOM_STEP = 1.5;
/** Un pas des flèches sur l’image zoomée : cette part de la scène. */
export const PAN_STEP = 0.1;

export interface ViewerZoom {
  /** Multiplie le zoom par `factor`, autour du centre de la scène. */
  zoomBy(factor: number): void;
  /** L’image entière, ajustée à la fenêtre. */
  reset(): void;
  /**
   * Fait défiler l’image zoomée de `dx` et `dy`, en parts de la scène : positif, on voit plus
   * à droite ou plus bas. Faux si l’image est entière : il n’y a rien à faire défiler.
   */
  panBy(dx: number, dy: number): boolean;
}

/**
 * Zoom de la visionneuse du bureau. `resetKey` change avec l’image affichée : la suivante
 * arrive entière. Rend de quoi zoomer depuis les boutons et le clavier.
 */
export function useViewerZoom(
  viewer: RefObject<HTMLElement | null>,
  enabled: boolean,
  resetKey: string,
): RefObject<ViewerZoom | null> {
  const api = useRef<ViewerZoom | null>(null);
  useEffect(() => {
    const root = viewer.current;
    const stage = root?.querySelector<HTMLElement>(".viewer-stage");
    if (!enabled || !root || !stage) return;
    let view: View = FIT;
    let drag: { start: Point; from: View; frame: Frame } | null = null;

    const local = (e: MouseEvent): Point => {
      const box = stage.getBoundingClientRect();
      return { x: e.clientX - box.left, y: e.clientY - box.top };
    };
    /** L’image affichée à zoom 1, comme au téléphone : son cadre moins la vue appliquée. */
    const measure = (): Frame | null => {
      const box = stage.querySelector<HTMLImageElement>("img:not([hidden])")?.getBoundingClientRect();
      if (!box?.width || !box.height) return null;
      const area = stage.getBoundingClientRect();
      return {
        cx: box.left + box.width / 2 - view.x - area.left,
        cy: box.top + box.height / 2 - view.y - area.top,
        width: box.width / view.zoom,
        height: box.height / view.zoom,
        stageWidth: area.width,
        stageHeight: area.height,
      };
    };
    const show = (next: View) => {
      view = next;
      root.style.setProperty("--zoom", String(next.zoom));
      root.style.setProperty("--zoom-x", `${next.x}px`);
      root.style.setProperty("--zoom-y", `${next.y}px`);
      root.classList.toggle("viewer-zoomed", next.zoom > 1);
    };
    const zoomAt = (zoom: number, at: Point) => {
      const frame = measure();
      if (frame) show(zoomTo(view, zoom, at, at, frame));
    };
    const center = (): Point => {
      const box = stage.getBoundingClientRect();
      return { x: box.width / 2, y: box.height / 2 };
    };
    // L’annonce passe par `announce` du store, pas par la région `status` de la visionneuse :
    // celle-ci n’existe qu’à plusieurs images, et `announce` sait redire une même phrase (#500).
    const annoncer = () =>
      announce(view.zoom <= 1 ? "Taille d’origine" : `Zoom ${Math.round(view.zoom * 100)}\u00a0%`);
    api.current = {
      zoomBy: (factor) => {
        zoomAt(view.zoom * factor, center());
        annoncer();
      },
      reset: () => {
        show(FIT);
        annoncer();
      },
      panBy: (dx, dy) => {
        if (view.zoom <= 1) return false;
        const frame = measure();
        if (!frame) return true;
        // Voir plus à droite, c’est pousser l’image vers la gauche.
        const x = view.x - dx * frame.stageWidth;
        const y = view.y - dy * frame.stageHeight;
        show(clampView({ zoom: view.zoom, x, y }, frame));
        return true;
      },
    };

    const onImage = (e: Event) => e.target instanceof HTMLImageElement;
    const dblclick = (e: MouseEvent) => {
      if (!onImage(e)) return;
      const frame = measure();
      // Un seul changement de zoom, comme un cran : il s’annonce.
      if (frame) {
        show(doubleTap(view, local(e), frame));
        annoncer();
      }
    };
    // Pincer le pavé tactile du Mac arrive en molette avec Ctrl : le zoom suit les doigts.
    const wheel = (e: WheelEvent) => {
      if (!e.ctrlKey) return;
      e.preventDefault();
      zoomAt(view.zoom * Math.exp(-e.deltaY / 100), local(e));
    };
    const down = (e: PointerEvent) => {
      if (view.zoom <= 1 || e.button !== 0 || !onImage(e)) return;
      const frame = measure();
      if (!frame) return;
      e.preventDefault();
      drag = { start: local(e), from: view, frame };
      try {
        stage.setPointerCapture(e.pointerId);
      } catch {
        // Pointeur inconnu du navigateur (événement créé par un essai) : rien à capturer.
      }
      root.classList.add("viewer-dragging");
    };
    const move = (e: PointerEvent) => {
      if (!drag) return;
      const at = local(e);
      const { from, start, frame } = drag;
      show(clampView({ zoom: from.zoom, x: from.x + at.x - start.x, y: from.y + at.y - start.y }, frame));
    };
    const up = () => {
      drag = null;
      root.classList.remove("viewer-dragging");
    };

    show(FIT);
    stage.addEventListener("dblclick", dblclick);
    stage.addEventListener("wheel", wheel, { passive: false });
    stage.addEventListener("pointerdown", down);
    stage.addEventListener("pointermove", move);
    stage.addEventListener("pointerup", up);
    stage.addEventListener("pointercancel", up);
    return () => {
      api.current = null;
      stage.removeEventListener("dblclick", dblclick);
      stage.removeEventListener("wheel", wheel);
      stage.removeEventListener("pointerdown", down);
      stage.removeEventListener("pointermove", move);
      stage.removeEventListener("pointerup", up);
      stage.removeEventListener("pointercancel", up);
      root.classList.remove("viewer-zoomed", "viewer-dragging");
    };
  }, [viewer, enabled, resetKey]);
  return api;
}
