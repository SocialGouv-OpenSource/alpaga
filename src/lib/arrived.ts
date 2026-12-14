// Messages arrivés plus bas pendant qu'on lit plus haut dans la conversation (#358) :
// ceux des autres, plus récents que le dernier message qu'on voyait en quittant le
// bas de la liste. Ils font apparaître le bouton « ↓ N nouveaux messages ».

import type { Message } from "./types";

/** Ce qui compte comme un message : ni ses propres messages, ni les arrivées et départs. */
const COUNTED: ReadonlySet<Message["kind"]> = new Set(["text", "notice", "emote", "image", "file", "video", "audio", "utd"]);

/** Heure du dernier message de la liste : le repère pris en quittant le bas. */
export const lastSeen = (items: Message[]): number => items[items.length - 1]?.ts ?? 0;

/** Messages des autres arrivés après le repère `since` ; aucun sans repère (on est en bas). */
export function arrivedBelow(items: Message[], since: number | null): number {
  if (since === null) return 0;
  return items.filter((m) => m.ts > since && !m.own && COUNTED.has(m.kind)).length;
}
