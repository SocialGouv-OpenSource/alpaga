// Image en grand au doigt (#336) : pincer ou toucher deux fois pour zoomer, faire
// glisser l’image zoomée, la glisser vers le bas pour la fermer, ou de côté pour passer à
// l’image voisine du canal (#2045). Sans dépendance :
// les calculs sont purs, le crochet les applique à la visionneuse de #144.

import { useEffect, useRef, type RefObject } from "react";
import { reducedMotion } from "../lib/motion";

/** Zoom le plus fort, par rapport à l’image ajustée à l’écran. */
export const MAX_ZOOM = 4;
/** Zoom d’un double toucher, sur le point touché. */
export const TAP_ZOOM = 2.5;
/** Glissement vers le bas, en pixels, au-delà duquel l’image se ferme. */
export const DISMISS_DISTANCE = 120;
/** Part de la largeur de la scène au-delà de laquelle un glissement de côté change d’image. */
export const TURN_SHARE = 1 / 4;
/** Ou glissement plus court, mais rapide : en pixels par milliseconde. */
export const DISMISS_SPEED = 0.6;
/** Durée du départ de l’image, avant que la visionneuse ne se ferme ou ne montre la voisine, en millisecondes. */
const LEAVE_DELAY = 200;
/** Au-delà, en pixels, le doigt glisse : ce n’est plus un toucher. */
const TAP_SLOP = 10;
/** Deux touchers forment un double toucher dans ce délai, en millisecondes… */
const DOUBLE_TAP_DELAY = 300;
/** … et à cette distance l’un de l’autre, en pixels. */
const DOUBLE_TAP_SLOP = 30;

export interface Point {
  x: number;
  y: number;
}

/** Zoom de l’image, et décalage de son centre, en pixels d’écran. */
export interface View {
  zoom: number;
  x: number;
  y: number;
}

/** L’image ajustée à l’écran, sans zoom ni décalage. */
export const FIT: View = { zoom: 1, x: 0, y: 0 };

/**
 * L’image à zoom 1 dans la scène : son centre et sa taille, puis la taille de la
 * scène, en pixels d’écran depuis le coin de la scène.
 */
export interface Frame {
  cx: number;
  cy: number;
  width: number;
  height: number;
  stageWidth: number;
  stageHeight: number;
}

/**
 * Décalage permis sur un axe : plus grande que la scène, l’image la couvre ; plus
 * petite, elle y reste entière. `size` est sa taille zoomée.
 */
function bound(offset: number, center: number, size: number, stage: number): number {
  // Décalages qui mettent son bord de début, puis son bord de fin, à celui de la scène.
  const start = size / 2 - center;
  const end = stage - center - size / 2;
  return Math.min(Math.max(start, end), Math.max(Math.min(start, end), offset));
}

/** La vue permise la plus proche : zoom de 1 à MAX_ZOOM, et pas de vide évitable. */
export function clampView(view: View, frame: Frame): View {
  const zoom = Math.min(MAX_ZOOM, view.zoom);
  if (zoom <= 1) return FIT;
  return {
    zoom,
    x: bound(view.x, frame.cx, frame.width * zoom, frame.stageWidth),
    y: bound(view.y, frame.cy, frame.height * zoom, frame.stageHeight),
  };
}

/**
 * Vue au zoom `zoom`, où le point de l’image qui était sous `from` vient sous `to` :
 * en pinçant, l’image grandit et suit les doigts à la fois.
 */
export function zoomTo(view: View, zoom: number, from: Point, to: Point, frame: Frame): View {
  const next = Math.min(MAX_ZOOM, Math.max(1, zoom));
  // Ce point de l’image, à zoom 1, depuis son centre.
  const px = (from.x - frame.cx - view.x) / view.zoom;
  const py = (from.y - frame.cy - view.y) / view.zoom;
  return clampView({ zoom: next, x: to.x - frame.cx - next * px, y: to.y - frame.cy - next * py }, frame);
}

/** Double toucher : zoome sur le point touché, ou revient à l’image entière. */
export function doubleTap(view: View, at: Point, frame: Frame): View {
  return view.zoom > 1 ? FIT : zoomTo(FIT, TAP_ZOOM, at, at, frame);
}

/** Le glissement vers le bas ferme-t-il l’image ? `speed` en pixels par milliseconde. */
export function dismisses(dy: number, speed: number): boolean {
  return dy > DISMISS_DISTANCE || (dy > 24 && speed > DISMISS_SPEED);
}

/**
 * L’image que montre un glissement de côté (#2045) : vers la gauche la suivante (1), vers la
 * droite la précédente (-1), ou aucune (0). Un doigt revenu vif en sens inverse annule.
 */
export function turns(dx: number, speed: number, width: number): -1 | 0 | 1 {
  const step = dx < 0 ? 1 : -1;
  const along = dx < 0 ? -speed : speed;
  const far = Math.abs(dx);
  if (along < -DISMISS_SPEED) return 0;
  return far > width * TURN_SHARE || (far > 24 && along > DISMISS_SPEED) ? step : 0;
}

/** Position du doigt sur l’axe du geste, et sa vitesse lissée, en pixels par milliseconde. */
interface Track {
  at: number;
  position: number;
  speed: number;
}

/** Vitesse lissée : un seul mouvement du doigt donne une mesure bruitée. */
function follow(track: Track, position: number, at: number): Track {
  const elapsed = at - track.at;
  if (elapsed <= 0) return track;
  return { at, position, speed: 0.6 * ((position - track.position) / elapsed) + 0.4 * track.speed };
}

/** La vitesse du doigt qui se lève : arrêté depuis un moment, il n’en a plus. */
const speedAt = (track: Track, at: number) => (at - track.at > 100 ? 0 : track.speed);

type Gesture =
  /** Un doigt posé, qui n’a pas encore bougé. */
  | { kind: "press"; start: Point; at: number }
  | { kind: "pinch"; from: View; a: Point; b: Point }
  | { kind: "pan"; from: View; start: Point }
  /** À zoom 1, vers le bas : l’image suit le doigt, et se ferme si elle va assez loin. */
  | { kind: "dismiss"; start: Point; track: Track }
  /** À zoom 1, de côté, dans un canal à plusieurs images : l’image suit le doigt, puis laisse place à sa voisine. */
  | { kind: "turn"; start: Point; track: Track }
  /** Geste sans effet (de côté sur une image seule, ou doigt resté après un pincement) : jusqu’au dernier doigt levé. */
  | { kind: "none" };

const middle = (a: Point, b: Point): Point => ({ x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 });
const distance = (a: Point, b: Point) => Math.hypot(a.x - b.x, a.y - b.y);

/** Ce que les gestes demandent à la visionneuse. */
export interface ViewerActions {
  dismiss: () => void;
  /** Y a-t-il une image voisine, avant (-1) ou après (1) ? */
  canTurn: (step: -1 | 1) => boolean;
  turn: (step: -1 | 1) => void;
}

/**
 * Gestes de la visionneuse au téléphone, sur sa scène (`.viewer-stage`). La vue
 * passe par des variables CSS de la visionneuse, sans rendu de React à chaque
 * mouvement du doigt. Une rotation de l’écran remet l’image entière, comme un changement
 * d’image (`image`, son identifiant).
 */
export function useViewerGestures(viewer: RefObject<HTMLElement | null>, actions: ViewerActions, enabled: boolean, image: string) {
  const latest = useRef(actions);
  latest.current = actions;
  /** L’image arrive d’un glissement : le côté d’où elle entre (1 : la droite). */
  const entering = useRef<-1 | 0 | 1>(0);
  useEffect(() => {
    const root = viewer.current;
    const stage = root?.querySelector<HTMLElement>(".viewer-stage");
    if (!enabled || !root || !stage) return;
    let view = FIT;
    let gesture: Gesture = { kind: "none" };
    let frame: Frame | null = null;
    let lastTap: { at: number; point: Point } | null = null;
    /** Glissée assez loin, l’image part : la visionneuse se ferme, ou montre la voisine, à la fin de ce départ. */
    let leaving: number | undefined;
    const pointers = new Map<number, Point>();

    /** Position dans la scène, qui ne bouge pas avec l’image. */
    const local = (e: PointerEvent): Point => {
      const box = stage.getBoundingClientRect();
      return { x: e.clientX - box.left, y: e.clientY - box.top };
    };
    /**
     * L’image affichée (la vignette, puis l’image entière) à zoom 1, au pixel près : son
     * cadre à l’écran, moins la vue qui lui est appliquée. offset* arrondit à l’entier, une
     * erreur que le zoom multiplie.
     */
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
    /** Affiche la vue ; `settle` l’anime (retour en place, double toucher), `fade` éclaircit le fond. */
    const show = (next: View, { settle = false, fade = 0 } = {}) => {
      view = next;
      root.classList.toggle("viewer-settle", settle);
      root.style.setProperty("--zoom", String(next.zoom));
      root.style.setProperty("--zoom-x", `${next.x}px`);
      root.style.setProperty("--zoom-y", `${next.y}px`);
      root.style.setProperty("--dismiss", String(fade));
    };

    const down = (e: PointerEvent) => {
      if (leaving !== undefined || (e.pointerType === "mouse" && e.button !== 0)) return;
      // Premier doigt posé : aucun autre n’est à l’écran. Un doigt dont la fin n’est jamais
      // arrivée (geste repris par le système) ne compte plus, et le suivant ne pince pas.
      if (e.isPrimary) pointers.clear();
      if (pointers.size >= 2) return;
      const point = local(e);
      pointers.set(e.pointerId, point);
      // Les événements suivants viennent ici, même si le doigt sort de la scène.
      try {
        stage.setPointerCapture(e.pointerId);
      } catch {
        // Pointeur inconnu du navigateur (événement créé par un essai) : rien à capturer.
      }
      // L’animation en cours s’arrête, l’image à sa place d’arrivée : elle suit le doigt sans
      // retard, et la mesure part de la vue affichée.
      root.classList.remove("viewer-settle");
      frame = measure();
      if (pointers.size === 2) {
        const [a, b] = [...pointers.values()] as [Point, Point];
        gesture = frame && distance(a, b) > 0 ? { kind: "pinch", from: view, a, b } : { kind: "none" };
        lastTap = null;
      } else {
        gesture = { kind: "press", start: point, at: e.timeStamp };
      }
    };

    const move = (e: PointerEvent) => {
      if (!pointers.has(e.pointerId)) return;
      const point = local(e);
      pointers.set(e.pointerId, point);
      if (!frame) return;
      switch (gesture.kind) {
        case "pinch": {
          const [a, b] = [...pointers.values()] as [Point, Point];
          const zoom = (gesture.from.zoom * distance(a, b)) / distance(gesture.a, gesture.b);
          show(zoomTo(gesture.from, zoom, middle(gesture.a, gesture.b), middle(a, b), frame));
          break;
        }
        case "press": {
          const dx = point.x - gesture.start.x;
          const dy = point.y - gesture.start.y;
          if (Math.hypot(dx, dy) < TAP_SLOP) return;
          lastTap = null;
          if (view.zoom > 1) gesture = { kind: "pan", from: view, start: gesture.start };
          // À zoom 1, vers le bas ferme l’image ; de côté, passe à sa voisine, s’il y en a une.
          else if (dy > Math.abs(dx)) gesture = { kind: "dismiss", start: gesture.start, track: { at: e.timeStamp, position: point.y, speed: 0 } };
          else if (Math.abs(dx) > Math.abs(dy) && (latest.current.canTurn(-1) || latest.current.canTurn(1)))
            gesture = { kind: "turn", start: gesture.start, track: { at: e.timeStamp, position: point.x, speed: 0 } };
          else gesture = { kind: "none" };
          move(e);
          break;
        }
        case "pan": {
          const { from, start } = gesture;
          show(clampView({ zoom: from.zoom, x: from.x + point.x - start.x, y: from.y + point.y - start.y }, frame));
          break;
        }
        case "dismiss": {
          const dy = point.y - gesture.start.y;
          gesture.track = follow(gesture.track, point.y, e.timeStamp);
          // Vers le haut, l’image résiste : ce sens ne ferme rien.
          show({ zoom: 1, x: 0, y: dy > 0 ? dy : dy / 4 }, { fade: Math.min(1, Math.max(0, dy) / (frame.stageHeight / 2)) });
          break;
        }
        case "turn": {
          const dx = point.x - gesture.start.x;
          gesture.track = follow(gesture.track, point.x, e.timeStamp);
          // Au bout de la liste, l’image résiste : il n’y a rien de ce côté.
          show({ zoom: 1, x: latest.current.canTurn(dx < 0 ? 1 : -1) ? dx : dx / 4, y: 0 });
          break;
        }
        case "none":
          break;
      }
    };

    const up = (e: PointerEvent) => {
      if (!pointers.delete(e.pointerId)) return;
      const cancelled = e.type === "pointercancel";
      switch (gesture.kind) {
        case "pinch": {
          // Un doigt reste : il déplace l’image zoomée, depuis sa position, sans saut.
          const rest = [...pointers.values()][0];
          gesture = rest && view.zoom > 1 ? { kind: "pan", from: view, start: rest } : { kind: "none" };
          // Second doigt posé puis levé sans pincer, pendant un glissement : l’image revient.
          if (view.zoom <= 1) show(FIT, { settle: true });
          break;
        }
        case "press": {
          const pressed = gesture.at;
          gesture = { kind: "none" };
          if (cancelled || !frame) return;
          const point = local(e);
          // Un doigt resté posé n’est pas un toucher.
          if (e.timeStamp - pressed > DOUBLE_TAP_DELAY) lastTap = null;
          else if (lastTap && e.timeStamp - lastTap.at < DOUBLE_TAP_DELAY && distance(point, lastTap.point) < DOUBLE_TAP_SLOP) {
            lastTap = null;
            show(doubleTap(view, point, frame), { settle: true });
          } else {
            lastTap = { at: e.timeStamp, point };
          }
          break;
        }
        case "dismiss": {
          const dy = local(e).y - gesture.start.y;
          const speed = speedAt(gesture.track, e.timeStamp);
          gesture = { kind: "none" };
          if (cancelled || !dismisses(dy, speed)) {
            show(FIT, { settle: true });
            break;
          }
          // L’image part vers le bas, puis la visionneuse se ferme, une fois le toucher fini.
          show({ zoom: 1, x: 0, y: frame ? frame.stageHeight : dy }, { settle: true, fade: 1 });
          leaving = window.setTimeout(() => latest.current.dismiss(), LEAVE_DELAY);
          break;
        }
        case "turn": {
          const step = cancelled || !frame ? 0 : turns(local(e).x - gesture.start.x, speedAt(gesture.track, e.timeStamp), frame.stageWidth);
          gesture = { kind: "none" };
          if (!step || !frame || !latest.current.canTurn(step)) {
            show(FIT, { settle: true });
            break;
          }
          // Sans animation si le téléphone le demande : la voisine prend la place aussitôt.
          if (reducedMotion()) {
            latest.current.turn(step);
            break;
          }
          show({ zoom: 1, x: -step * frame.stageWidth, y: 0 }, { settle: true });
          leaving = window.setTimeout(() => {
            leaving = undefined;
            // La voisine a pu disparaître pendant le départ (message supprimé).
            if (!latest.current.canTurn(step)) return show(FIT, { settle: true });
            entering.current = step;
            latest.current.turn(step);
          }, LEAVE_DELAY);
          break;
        }
        case "pan":
          if (pointers.size === 0) gesture = { kind: "none" };
          break;
        case "none":
          break;
      }
    };

    const reset = () => show(FIT);
    // À la souris (?mobile dans un navigateur), l’image partirait en glisser-déposer au
    // premier mouvement, et la page ne recevrait plus rien du geste.
    const noDrag = (e: DragEvent) => e.preventDefault();
    // Le doigt ne fait rien défiler sous la visionneuse : dans la WebView d’iOS, malgré
    // touch-action, la liste des messages, dessous, a défilé pendant un glissement.
    const noScroll = (e: TouchEvent) => {
      if (e.cancelable) e.preventDefault();
    };
    if (entering.current) {
      // Posée hors de la scène, du côté d’où elle vient, puis amenée à sa place.
      show({ zoom: 1, x: entering.current * stage.clientWidth, y: 0 });
      stage.querySelector("img:not([hidden])")?.getBoundingClientRect();
      entering.current = 0;
      show(FIT, { settle: true });
    } else show(FIT);
    stage.addEventListener("pointerdown", down);
    stage.addEventListener("pointermove", move);
    stage.addEventListener("pointerup", up);
    stage.addEventListener("pointercancel", up);
    stage.addEventListener("dragstart", noDrag);
    stage.addEventListener("touchmove", noScroll, { passive: false });
    window.addEventListener("resize", reset);
    return () => {
      window.clearTimeout(leaving);
      stage.removeEventListener("touchmove", noScroll);
      stage.removeEventListener("pointerdown", down);
      stage.removeEventListener("pointermove", move);
      stage.removeEventListener("pointerup", up);
      stage.removeEventListener("pointercancel", up);
      stage.removeEventListener("dragstart", noDrag);
      window.removeEventListener("resize", reset);
    };
  }, [viewer, enabled, image]);
}
