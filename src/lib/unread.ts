// Ce que compte la pastille d'un salon (#491) : ses mentions. Dans une conversation privée,
// à deux ou à plusieurs, chaque message compte comme une mention : la pastille donne le
// nombre de ses messages non lus. La pastille de l'icône de l'app fait le même compte dans
// le moteur (`badge_count`, `src-tauri/src/notifications.rs`) : les deux règles vont ensemble.

import type { Channel } from "./types";

type Counted = Pick<Channel, "kind" | "notify" | "unread" | "unreadCount" | "mentions">;

/**
 * Salon où chaque message compte comme une mention : une conversation privée, ou un canal
 * réglé sur « Tous les messages ». Une conversation réglée sur « Mentions et mots-clés »
 * compte comme un canal ; un salon en sourdine ne garde que ses mentions.
 */
export function everyMessageCounts(c: Pick<Channel, "kind" | "notify">): boolean {
  if (c.notify === "all") return true;
  if (c.notify === "mentions" || c.notify === "mute") return false;
  return c.kind === "dm" || c.kind === "group";
}

/**
 * Nombre de la pastille d'un salon : ses mentions ; là où chaque message compte, ses
 * messages non lus, et au moins 1 tant que le salon est non lu (réponse de fil seule, salon
 * marqué non lu).
 */
export function mentionCount(c: Counted): number {
  if (everyMessageCounts(c) && (c.unread || c.mentions > 0)) return Math.max(c.mentions, c.unreadCount ?? 0, 1);
  return c.mentions;
}
