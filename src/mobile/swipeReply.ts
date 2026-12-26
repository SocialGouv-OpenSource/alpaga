// Glisser un message vers la droite pour y répondre en le citant (#963), comme dans Element. Un
// raccourci : l’appui long et « Plus d’actions » font la même chose (RGAA 7.1, WCAG 2.5.1).
// Le doigt ramené avant d’être levé annule (WCAG 2.5.2).

import { canReply, startReply } from "../lib/store";
import { getNav } from "./nav";
import { findMessage } from "./Sheets";

/** Bande laissée au retour du système, de chaque côté de l’écran, en pixels. */
const EDGE = 32;
/** Au-delà, en pixels, le doigt glisse : son premier mouvement dit dans quel sens. */
const SLOP = 10;
/** Glissement, une fois `SLOP` passé, à partir duquel lever le doigt répond. */
const REPLY_AT = 56;
/** Le message ne va pas plus loin, même si le doigt continue. */
const FARTHEST = 76;

/** Le premier mouvement net : vers la droite, il glisse le message ; sinon, le navigateur le garde. */
function direction(dx: number, dy: number): "wait" | "reply" | "leave" {
  if (Math.hypot(dx, dy) < SLOP) return "wait";
  // Nettement plus en largeur qu’en hauteur : un défilement un peu penché reste un défilement.
  return dx > Math.abs(dy) * 1.5 ? "reply" : "leave";
}

/** Déplacement du message sous le doigt : il suit, puis résiste une fois la réponse acquise. */
function travel(dx: number): number {
  const along = Math.max(0, dx - SLOP);
  return along <= REPLY_AT ? along : Math.min(FARTHEST, REPLY_AT + (along - REPLY_AT) * 0.25);
}

const replies = (dx: number) => dx - SLOP >= REPLY_AT;

/** Sous le doigt, ce qui défile déjà de côté (code, tableau) ou se règle en glissant garde le geste. */
function keepsGesture(from: Element, msg: Element): boolean {
  if (from.closest("input, textarea, select, audio, video")) return true;
  for (let el: Element | null = from; el && el !== msg; el = el.parentElement)
    if (el.scrollWidth > el.clientWidth && /auto|scroll/.test(getComputedStyle(el).overflowX)) return true;
  return false;
}

/**
 * À poser en `ref` sur l’écran d’un canal ou d’un fil (`data-room`, `data-thread`). Écouteurs natifs :
 * ceux de React sont passifs, et `preventDefault` doit retenir le défilement une fois le geste pris.
 */
export function swipeToReply(layer: HTMLElement | null) {
  if (!layer) return;
  let start: { x: number; y: number; msg: HTMLElement } | null = null;
  let taken = false;
  let dx = 0;
  let back: { msg: HTMLElement; timer: number } | null = null;

  /** Le message d’un écran, s’il est à portée de réponse dans la zone de saisie de cet écran. */
  const target = (msg: HTMLElement) => {
    const roomId = layer.dataset.room;
    const threadRoot = layer.dataset.thread || null;
    const found = roomId && msg.dataset.id ? findMessage(roomId, threadRoot, msg.dataset.id) : null;
    // Premier message d’un fil encore inconnu du fil : la réponse irait dans le canal, sous cet écran.
    if (!roomId || !found || found.threadRoot !== threadRoot || !canReply(found.m)) return null;
    return { roomId, threadRoot, m: found.m };
  };
  const clear = (msg: HTMLElement) => {
    delete msg.dataset.swipe;
    msg.style.removeProperty("--swipe");
  };
  const settle = () => {
    if (!back) return;
    window.clearTimeout(back.timer);
    clear(back.msg);
    back = null;
  };
  const drop = () => {
    if (start && taken) {
      const { msg } = start;
      msg.dataset.swipe = "back";
      msg.style.setProperty("--swipe", "0px");
      back = { msg, timer: window.setTimeout(settle, 200) };
    }
    start = null;
    taken = false;
  };

  const down = (e: TouchEvent) => {
    drop();
    settle();
    const t = e.touches[0];
    if (e.touches.length !== 1 || !t || t.clientX < EDGE || t.clientX > window.innerWidth - EDGE) return;
    const from = e.target instanceof Element ? e.target : null;
    const msg = from?.closest<HTMLElement>(".msg[data-id]");
    if (!from || !msg || keepsGesture(from, msg) || !target(msg)) return;
    start = { x: t.clientX, y: t.clientY, msg };
  };
  const move = (e: TouchEvent) => {
    const t = e.touches[0];
    if (!start || !t) return;
    dx = t.clientX - start.x;
    if (!taken) {
      const way = direction(dx, t.clientY - start.y);
      if (way === "wait") return;
      // L’appui long a déjà ouvert ses actions, ou le défilement a commencé : le geste n’est plus à nous.
      if (way === "leave" || getNav().sheet || !e.cancelable) {
        start = null;
        return;
      }
      taken = true;
    }
    if (e.cancelable) e.preventDefault();
    const { msg } = start;
    const ready = replies(dx);
    if (ready && msg.dataset.swipe !== "ready") navigator.vibrate?.(10);
    msg.dataset.swipe = ready ? "ready" : "move";
    msg.style.setProperty("--swipe", `${travel(dx)}px`);
  };
  const up = (e: TouchEvent) => {
    if (!start || !taken) {
      start = null;
      return;
    }
    // Pas de clic sur le lien ou l’image d’où le doigt est parti.
    if (e.cancelable) e.preventDefault();
    const reply = replies(dx) ? target(start.msg) : null;
    drop();
    if (!reply) return;
    startReply(reply.roomId, reply.threadRoot, reply.m);
    // Le focus tout de suite, pendant le geste : iOS n’ouvre le clavier qu’à cette condition.
    layer.querySelector<HTMLTextAreaElement>(".composer[data-draft] textarea")?.focus();
  };

  layer.addEventListener("touchstart", down, { passive: true });
  layer.addEventListener("touchmove", move, { passive: false });
  layer.addEventListener("touchend", up, { passive: false });
  layer.addEventListener("touchcancel", drop);
  return () => {
    drop();
    settle();
    layer.removeEventListener("touchstart", down);
    layer.removeEventListener("touchmove", move);
    layer.removeEventListener("touchend", up);
    layer.removeEventListener("touchcancel", drop);
  };
}
