// Rangée d'un salon dans la liste du téléphone, comme au bureau (#384, #410) : un salon non
// lu ressort en gras, avec le nombre de ses non-lus ou ses mentions ; un salon lu passe en
// retrait. Un canal en sourdine se tait : en retrait, sans gras ni nombre, seule la pastille
// rouge des mentions reste (#391).

import type { Channel } from "../lib/types";

export interface RowState {
  /** En gras : non lu, ou invitation. */
  unread: boolean;
  /** Nombre de non-lus dans la pastille grise ; 0 sans pastille. */
  count: number;
  /** Mentions, dans la pastille rouge, qui passe avant le nombre. */
  mentions: number;
  /** Non lu sans nombre (réponses de fil seules, salon marqué non lu) : un point. */
  dot: boolean;
}

export function rowState(c: Pick<Channel, "unread" | "invited" | "notify" | "unreadCount" | "mentions">): RowState {
  const silent = c.notify === "mute";
  const unread = Boolean(c.unread || c.invited) && !silent;
  const count = c.invited || silent || c.mentions > 0 ? 0 : (c.unreadCount ?? 0);
  return { unread, count, mentions: c.mentions, dot: unread && c.mentions === 0 && count === 0 };
}
