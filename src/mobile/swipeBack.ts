// iPhone : revenir à l’écran du dessous en glissant depuis le bord gauche (#1447), comme dans les
// autres apps. Un raccourci : la flèche du haut fait la même chose (RGAA 7.1, WCAG 2.5.1), et le
// doigt ramené avant d’être levé annule (WCAG 2.5.2). Le geste de WKWebView ne convient pas : il
// active aussi « suivant » depuis le bord droit, que l’app prend pour un retour.

import { flushSync } from "react-dom";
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
  let returning: { layer: HTMLElement; timer: number } | null = null;

  const clear = (layer: HTMLElement) => {
    delete layer.dataset.back;
    layer.style.removeProperty("--back");
  };
  const settle = () => {
    if (!returning) return;
    window.clearTimeout(returning.timer);
    clear(returning.layer);
    returning = null;
  };
  /** Geste abandonné : l’écran reprend sa place. */
  const drop = () => {
    if (start && taken) {
      const { layer } = start;
      layer.dataset.back = "end";
      layer.style.setProperty("--back", "0px");
      returning = { layer, timer: window.setTimeout(settle, SLIDE) };
    }
    start = null;
    taken = false;
  };
  /**
   * L’écran se ferme tout de suite, pendant le geste : le focus revient à celui du dessous comme
   * avec la flèche. Fermé après l’animation, donc hors du geste, iOS n’ouvrait plus le clavier au
   * « glisser pour répondre » suivant. Ce qui finit de glisser n’est plus que son image.
   */
  const leave = (layer: HTMLElement) => {
    const scrolled = [...layer.querySelectorAll("*")].flatMap((el) => (el.scrollTop > 0 ? [{ el, top: el.scrollTop }] : []));
    flushSync(close);
    if (layer.isConnected) return clear(layer);
    if (still()) return;
    layer.inert = true;
    layer.dataset.back = "leave";
    root.append(layer);
    for (const { el, top } of scrolled) el.scrollTop = top;
    // Sa place de départ, calculée avant de la changer : sans cela, pas de transition.
    layer.getBoundingClientRect();
    layer.style.setProperty("--back", "100%");
    window.setTimeout(() => layer.remove(), SLIDE);
  };

  const down = (e: TouchEvent) => {
    drop();
    settle();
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
    if (layer.dataset.back !== "ready" && !fast) return drop();
    start = null;
    taken = false;
    leave(layer);
  };

  root.addEventListener("touchstart", down, { passive: true });
  root.addEventListener("touchmove", move, { passive: false });
  root.addEventListener("touchend", up, { passive: false });
  root.addEventListener("touchcancel", drop);
  return () => {
    settle();
    root.removeEventListener("touchstart", down);
    root.removeEventListener("touchmove", move);
    root.removeEventListener("touchend", up);
    root.removeEventListener("touchcancel", drop);
  };
}
