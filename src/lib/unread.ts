// Ce que compte la pastille rouge d'un salon (#491) : ses mentions. Dans une conversation
// privée, à deux ou à plusieurs, chaque message compte comme une mention : la pastille donne
// le nombre de ses messages non lus. Un canal réglé sur « Tous les messages » reste un canal :
// sa pastille est grise, avec le nombre de ses non-lus, et rouge pour ses mentions seulement.
// La pastille de l'icône de l'app fait le même compte dans le moteur (`badge_count`,
// `src-tauri/src/notifications.rs`) : les deux règles vont ensemble.

import type { Channel } from "./types";

type Counted = Pick<Channel, "kind" | "notify" | "unread" | "unreadCount" | "mentions"> &
  Partial<Pick<Channel, "unreadThreads">>;

/**
 * Salon où chaque message compte comme une mention : une conversation privée, à deux ou à
 * plusieurs. Réglée sur « Mentions et mots-clés », elle compte comme un canal ; en sourdine,
 * elle ne garde que ses mentions. Un canal n'en est jamais un, même réglé sur « Tous les
 * messages » : le rouge est pour les mentions.
 */
export function everyMessageCounts(c: Pick<Channel, "kind" | "notify">): boolean {
  if (c.notify === "mentions" || c.notify === "mute") return false;
  return c.kind === "dm" || c.kind === "group";
}

/**
 * Nombre de la pastille rouge d'un salon : ses mentions ; dans une conversation privée, ses
 * messages non lus. Une réponse de fil seule y compte pour 1 : un message attend, même si le
 * moteur ne compte pas les réponses des fils. Une conversation seulement marquée non lue n'a
 * pas de message à compter : 0, la rangée montre un point.
 */
export function mentionCount(c: Counted): number {
  if (!everyMessageCounts(c) || !(c.unread || c.mentions > 0)) return c.mentions;
  return Math.max(c.mentions, c.unreadCount ?? 0, c.unreadThreads?.length ? 1 : 0);
}
