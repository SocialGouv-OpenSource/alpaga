// Messages arrivés plus bas pendant qu'on lit plus haut dans la conversation (#358) :
// ceux des autres, placés après le dernier message qu'on voyait en quittant le bas de
// la liste. Ils font apparaître le bouton « ↓ N nouveaux messages ». Compter par
// position, et non par heure d'envoi (#484) : sur Tchap, fédéré, l'horloge d'un autre
// serveur peut dériver, et un message arrivé après peut porter une heure plus ancienne.

import type { Message } from "./types";

/** Ce qui compte comme un message : ni ses propres messages, ni les arrivées et départs. */
const COUNTED: ReadonlySet<Message["kind"]> = new Set(["text", "notice", "emote", "image", "file", "video", "audio", "utd"]);

/** Repère pris en quittant le bas : le dernier message de la liste, et son heure. */
export interface Seen {
  id: string | null;
  ts: number;
}

/** Le dernier message de la liste, comme repère ; liste vide : aucun message, heure zéro. */
export function lastSeen(items: Message[]): Seen {
  const last = items[items.length - 1];
  return { id: last?.id ?? null, ts: last?.ts ?? 0 };
}

/**
 * Messages des autres placés après le repère `since` ; aucun sans repère (on est en bas).
 * Le message du repère a pu sortir de la liste (fenêtre raccourcie) : l'heure d'envoi sert
 * alors, faute de mieux.
 */
export function arrivedBelow(items: Message[], since: Seen | null): number {
  if (since === null) return 0;
  const at = since.id === null ? -1 : items.findIndex((m) => m.id === since.id);
  const after = at >= 0 ? items.slice(at + 1) : items.filter((m) => m.ts > since.ts);
  return after.filter((m) => !m.own && COUNTED.has(m.kind)).length;
}
