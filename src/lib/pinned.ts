// Les liens des messages épinglés d’un canal : sa réunion Visio (la plus récente) et ses signets,
// lus par l’en-tête et la fenêtre du bureau, et par la feuille du canal au téléphone (#961).

import { messageLinks, type MessageLink } from "./markdown";
import { suiteLink, type SuiteLink } from "./suite";
import type { Message } from "./types";

/** Combien attendre les épinglés d’un canal, quand aucune salle n’est encore connue (#1382). */
export const PINS_WAIT_MS = 5000;

export interface PinnedLink extends MessageLink {
  /** Message épinglé qui porte le lien. */
  eventId: string;
  suite: SuiteLink | null;
}

/** Liens des messages épinglés : la visio du canal (la plus récente) et les signets. */
export function pinnedLinks(items: Message[]): { visio: PinnedLink | null; bookmarks: PinnedLink[] } {
  const all: PinnedLink[] = [];
  for (const m of items) {
    if (!m.eventId) continue;
    for (const link of messageLinks(m.body, m.html)) {
      if (!all.some((x) => x.href === link.href)) all.push({ ...link, eventId: m.eventId, suite: suiteLink(link.href) });
    }
  }
  let visio: PinnedLink | null = null;
  for (const link of all) if (link.suite?.room) visio = link;
  return { visio, bookmarks: all.filter((link) => link !== visio) };
}
