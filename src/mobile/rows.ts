// Rangée d'un salon dans la liste du téléphone (#410, #491) : un salon non lu ressort en
// gras, un salon lu passe en retrait. La pastille rouge compte les mentions ; dans une
// conversation privée, où chaque message compte comme une mention, les messages non lus.
// Des non-lus sans mention : un point, sans nombre. Un canal en sourdine se tait : en
// retrait, sans gras ni point, seule la pastille de ses mentions reste (#391).

import type { Channel } from "../lib/types";
import { everyMessageCounts, mentionCount } from "../lib/unread";

type Row = Pick<Channel, "kind" | "unread" | "invited" | "notify" | "unreadCount" | "mentions">;

export interface RowState {
  /** En gras : non lu, ou invitation. */
  unread: boolean;
  /** Nombre de la pastille rouge ; 0 sans pastille. */
  count: number;
  /** Non lu sans rien à compter : un point. */
  dot: boolean;
}

export function rowState(c: Row): RowState {
  const silent = c.notify === "mute";
  const unread = Boolean(c.unread || c.invited) && !silent;
  // Une invitation n'a pas encore de messages à compter.
  const count = c.invited ? c.mentions : mentionCount(c);
  return { unread, count, dot: unread && count === 0 };
}

/**
 * Le salon tel que le dit le nom accessible de sa rangée (`channelRowLabel`) : là où chaque
 * message compte, le nombre de la pastille est celui des non-lus (« Marie Lefèvre, 3 non
 * lus »), pas celui des mentions.
 */
export function spokenRow<C extends Row>(c: C): C {
  if (c.invited || !everyMessageCounts(c)) return c;
  return { ...c, mentions: 0, unreadCount: mentionCount(c) };
}
