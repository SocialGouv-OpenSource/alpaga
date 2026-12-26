// iPhone : revenir à l’écran du dessous en glissant depuis le bord gauche (#1447), comme dans les
// autres apps. Un raccourci : la flèche du haut fait la même chose (RGAA 7.1, WCAG 2.5.1), et le
// doigt ramené avant d’être levé annule (WCAG 2.5.2). Le geste de WKWebView ne convient pas : il
// active aussi « suivant » depuis le bord droit, que l’app prend pour un retour.

import { getNav } from "./nav";
import { IS_ANDROID } from "./platform";
import { EDGE, direction } from "./swipeReply";

/** Part de la largeur de l’écran à partir de laquelle lever le doigt revient en arrière. */
const FAR = 1 / 3;
/** Un geste vif suffit, même plus court : vitesse en pixels par milliseconde, et longueur. */
const FAST = 0.5;
const SHORTEST = 40;
/** Durée du glissement de fin, comme dans mobile.css. */
const SLIDE = 180;

const still = () => window.matchMedia("(prefers-reduced-motion: reduce)").matches;

/**
 * À poser en `ref` autour des écrans empilés (`.m-layer`) : `close` ferme celui du dessus. Android a
 * son propre geste de retour, qui arrive par l’historique.
 */
export function swipeBack(root: HTMLElement | null, close: () => void) {
  if (!root || IS_ANDROID) return;
  let start: { x: number; y: number; layer: HTMLElement } | null = null;
  let taken = false;
  let last = { x: 0, time: 0, speed: 0 };
  let end: { layer: HTMLElement; timer: number; closing: boolean } | null = null;

  const clear = (layer: HTMLElement) => {
    delete layer.dataset.back;
    layer.style.removeProperty("--back");
  };
  /** L’écran finit son glissement, vers la droite ou vers sa place. */
  const finish = (layer: HTMLElement, closing: boolean) => {
    const done = () => {
      end = null;
      // Fermé entre-temps par un autre chemin : rien d’autre à fermer.
      if (closing && layer.isConnected && !layer.inert) close();
      clear(layer);
    };
    if (still()) return done();
    layer.dataset.back = "end";
    layer.style.setProperty("--back", closing ? "100%" : "0px");
    end = { layer, timer: window.setTimeout(done, SLIDE), closing };
  };
  const drop = () => {
    if (start && taken) finish(start.layer, false);
    start = null;
    taken = false;
  };

  const down = (e: TouchEvent) => {
    drop();
    if (end?.closing) return;
    if (end) {
      window.clearTimeout(end.timer);
      clear(end.layer);
      end = null;
    }
    const t = e.touches[0];
    if (e.touches.length !== 1 || !t || t.clientX >= EDGE) return;
    const layer = e.target instanceof Element ? e.target.closest<HTMLElement>(".m-layer") : null;
    if (layer) start = { x: t.clientX, y: t.clientY, layer };
  };
  const move = (e: TouchEvent) => {
    const t = e.touches[0];
    if (!start || !t) return;
    const dx = t.clientX - start.x;
    if (!taken) {
      const way = direction(dx, t.clientY - start.y);
      if (way === "wait") return;
      // La liste défile, ou l’appui long a ouvert ses actions.
      if (way === "leave" || getNav().sheet || !e.cancelable) {
        start = null;
        return;
      }
      taken = true;
      last = { x: t.clientX, time: e.timeStamp, speed: 0 };
    }
    if (e.cancelable) e.preventDefault();
    const time = e.timeStamp - last.time;
    if (time > 0) last = { x: t.clientX, time: e.timeStamp, speed: (t.clientX - last.x) / time };
    const { layer } = start;
    layer.dataset.back = dx >= window.innerWidth * FAR ? "ready" : "move";
    layer.style.setProperty("--back", `${Math.max(0, dx)}px`);
  };
  const up = (e: TouchEvent) => {
    if (!start || !taken) {
      start = null;
      return;
    }
    // Pas de clic sur ce qui était sous le doigt au départ.
    if (e.cancelable) e.preventDefault();
    const { layer, x } = start;
    // Un doigt arrêté avant d’être levé n’a plus d’élan. Sans animation, seul compte le repère affiché.
    const fast = !still() && last.speed >= FAST && last.x - x >= SHORTEST && e.timeStamp - last.time < 80;
    start = null;
    taken = false;
    finish(layer, layer.dataset.back === "ready" || fast);
  };

  root.addEventListener("touchstart", down, { passive: true });
  root.addEventListener("touchmove", move, { passive: false });
  root.addEventListener("touchend", up, { passive: false });
  root.addEventListener("touchcancel", drop);
  return () => {
    if (end) window.clearTimeout(end.timer);
    root.removeEventListener("touchstart", down);
    root.removeEventListener("touchmove", move);
    root.removeEventListener("touchend", up);
    root.removeEventListener("touchcancel", drop);
  };
}
