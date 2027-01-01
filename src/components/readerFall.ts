// Pastilles « Lu par » (#1683) : quand une personne lit plus loin, sa pastille tombe de
// l’ancien message jusqu’au nouveau, au lieu de disparaître ici et de réapparaître là.

import { useLayoutEffect, useRef, type RefObject } from "react";
import { reducedMotion } from "../lib/motion";
import type { Message } from "../lib/types";

/** Une pastille arrivée plus bas : sur quel message elle était, où elle est, et son rang parmi celles qu’on y voit. */
export interface Fall {
  from: string;
  to: string;
  rank: number;
}

/** Le message où chaque personne s’est arrêtée. */
export function readerPlaces(items: Message[]): Map<string, string> {
  const places = new Map<string, string>();
  for (const m of items) for (const r of m.readers) places.set(r.userId, m.id);
  return places;
}

/**
 * Les pastilles qui tombent, parmi les `shown` premières de chaque message. Une personne comptée
 * dans « +N » n’a pas de pastille : si elle y entre, rien ne bouge ; si elle en sort, elle tombe
 * de son ancien message. Rien non plus pour une pastille qui remonte, ou dont l’ancien message
 * n’est plus dans la liste.
 */
export function fallsBetween(before: Map<string, string>, items: Message[], shown: number): Fall[] {
  const moved = items.flatMap((m, index) =>
    m.readers.slice(0, shown).flatMap((r, rank) => {
      const from = before.get(r.userId);
      return from && from !== m.id ? [{ from, to: m.id, rank, index }] : [];
    }),
  );
  if (!moved.length) return [];
  const at = new Map(items.map((m, index) => [m.id, index]));
  return moved
    .filter(({ from, index }) => (at.get(from) ?? Infinity) < index)
    .map(({ from, to, rank }) => ({ from, to, rank }));
}

/** Durée de la chute, rebond compris, et décalage entre deux pastilles : moins d’une demi-seconde en tout. */
const FALL_MS = 420;
const STAGGER_MS = 30;
const MAX_STAGGER = 2;

/** Taille d’une pastille, et sa distance au bas du message (`.readers`). */
const SIZE = 18;
const BOTTOM = 2;

const ACCELERATE = "cubic-bezier(0.55, 0, 1, 0.45)";
const SLOW_DOWN = "cubic-bezier(0, 0.55, 0.45, 1)";

function play(list: HTMLElement, falls: Fall[]) {
  const view = (list.closest(".scroller, .rhs-list") ?? list).getBoundingClientRect();
  const message = (id: string) => list.querySelector<HTMLElement>(`.msg[data-id="${CSS.escape(id)}"]`);
  // D’abord toutes les mesures, ensuite les animations : la page ne se remet en place qu’une fois.
  const ready = falls.flatMap(({ from, to, rank }) => {
    const origin = message(from)?.querySelector(".msg-body")?.getBoundingClientRect();
    const avatar = message(to)?.querySelectorAll<HTMLElement>(".readers .avatar")[rank];
    if (!origin || !avatar) return [];
    const top = origin.bottom - BOTTOM - SIZE;
    // Parti de hors de l’écran, on ne verrait qu’une pastille traverser la conversation.
    if (top < view.top || top + SIZE > view.bottom) return [];
    const height = avatar.getBoundingClientRect().top - top;
    return height > 0 ? [{ avatar, height }] : [];
  });
  ready.forEach(({ avatar, height }, i) => {
    avatar.animate(
      [
        { transform: `translateY(${-height}px)`, easing: ACCELERATE },
        { transform: "translateY(0)", offset: 0.65, easing: SLOW_DOWN },
        { transform: `translateY(${-Math.min(8, height * 0.15)}px)`, offset: 0.82, easing: ACCELERATE },
        { transform: "translateY(0)" },
      ],
      { duration: FALL_MS, delay: Math.min(i, MAX_STAGGER) * STAGGER_MS, fill: "backwards" },
    );
  });
}

/**
 * Fait tomber les pastilles quand `items` change. `first` : le premier bloc de la liste ;
 * `place` : la conversation ou le fil, d’où l’on repart de zéro en changeant de place.
 */
export function useReaderFall(first: RefObject<HTMLElement | null>, place: string, items: Message[], shown: number) {
  const last = useRef<{ place: string; readers: Map<string, string> } | null>(null);
  useLayoutEffect(() => {
    const before = last.current;
    last.current = { place, readers: readerPlaces(items) };
    const list = first.current?.parentElement;
    if (!list || before?.place !== place) return;
    const falls = fallsBetween(before.readers, items, shown);
    if (falls.length && !document.hidden && !reducedMotion()) play(list, falls);
  }, [first, place, items, shown]);
}
