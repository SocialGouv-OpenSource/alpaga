// Rangée d'un salon dans la liste du téléphone, comme au bureau (#384, #410) : un salon non
// lu ressort en gras, avec le nombre de ses non-lus dans la pastille grise ; un salon lu
// passe en retrait. La pastille rouge passe avant la grise (#491) : elle compte les mentions
// et, dans une conversation privée, où chaque message compte comme une mention, les messages
// non lus. Un canal réglé sur « Tous les messages » garde la pastille grise : le rouge est
// pour les mentions. Un canal en sourdine se tait : en retrait, sans gras ni nombre, seule la
// pastille rouge des mentions reste (#391).

import type { Channel } from "../lib/types";
import { everyMessageCounts, mentionCount } from "../lib/unread";

type Row = Pick<Channel, "kind" | "unread" | "invited" | "notify" | "unreadCount" | "mentions">;

export interface RowState {
  /** En gras : non lu, ou invitation. */
  unread: boolean;
  /** Nombre de non-lus dans la pastille grise ; 0 sans pastille. */
  count: number;
  /**
   * Nombre de la pastille rouge, qui passe avant la grise : les mentions, ou les messages non
   * lus d'une conversation privée.
   */
  mentions: number;
  /**
   * Non lu sans nombre (réponses de fil seules d'un canal, salon ou conversation privée
   * marqués non lus) : un point.
   */
  dot: boolean;
}

export function rowState(c: Row): RowState {
  const silent = c.notify === "mute";
  const unread = Boolean(c.unread || c.invited) && !silent;
  // Une invitation n'a pas encore de messages à compter.
  const mentions = c.invited ? c.mentions : mentionCount(c);
  const count = c.invited || silent || mentions > 0 ? 0 : (c.unreadCount ?? 0);
  return { unread, count, mentions, dot: unread && mentions === 0 && count === 0 };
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
