// Repère « Nouveaux messages » du canal ouvert (#358). Le moteur donne, avec les messages
// d'un canal, le premier qui suit la dernière position lue (`readMarker`, #366), s'il est
// parmi les messages chargés.

import type { Message } from "./types";

/** Pages d'historique, de 40 événements, chargées au plus pour trouver le repère. */
export const MARKER_PAGES = 10;

/** Ce que le moteur compte comme non lu : les messages des autres, sans arrivées ni départs. */
const COUNTED = new Set<Message["kind"]>(["text", "notice", "emote", "image", "file", "video", "audio", "utd"]);

export interface MarkerInput {
  items: Message[];
  atStart: boolean;
  readMarker: string | null;
  /** Non-lus du canal à son ouverture : `unreadCount`, ou 1 s'il était non lu sans nombre. */
  unread: number;
  /** Pages d'historique déjà chargées pour trouver le repère. */
  pages: number;
}

/**
 * Où poser le repère : `from`, l'`id` du premier message nouveau. `more` : il faut d'abord
 * charger l'historique plus haut.
 * - Canal lu à l'ouverture : pas de repère. La dernière position lue peut être en retard,
 *   par exemple si l'on a quitté Alpaga sans quitter le canal ; elle ne doit pas marquer
 *   comme nouveaux des messages déjà lus.
 * - Le repère du moteur, s'il est parmi les messages chargés.
 * - Sinon, tant que les messages des autres chargés sont moins nombreux que les non-lus,
 *   la position lue est plus haut : on charge l'historique, `MARKER_PAGES` fois au plus.
 *   Au-delà, ou au début du canal, le repère va au-dessus du premier message chargé : tout
 *   ce qui est là est nouveau.
 * - Sinon, tout est lu d'après la position lue : pas de repère.
 */
export function newMessagesLine({ items, atStart, readMarker, unread, pages }: MarkerInput): {
  from: string | null;
  more: boolean;
} {
  if (unread <= 0 || items.length === 0) return { from: null, more: false };
  if (readMarker && items.some((m) => m.id === readMarker)) return { from: readMarker, more: false };
  const others = items.filter((m) => !m.own && COUNTED.has(m.kind)).length;
  if (others >= unread) return { from: null, more: false };
  if (!atStart && pages < MARKER_PAGES) return { from: null, more: true };
  return { from: items[0].id, more: false };
}
