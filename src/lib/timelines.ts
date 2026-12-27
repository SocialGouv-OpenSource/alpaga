// Mémoire de la page (#703) : les fils des canaux quittés depuis longtemps sont raccourcis.

import type { TimelineState } from "./store";
import type { Message } from "./types";

/** Fils gardés en entier : ceux ouverts, et les derniers visités. */
export const RECENT_TIMELINES = 10;
/** Messages gardés des autres fils : les plus récents. */
export const TIMELINE_TAIL = 50;

/**
 * Les fils des canaux quittés restent dans la page : ils s’affichent tout de suite au retour,
 * et servent à la recherche, aux fils connus et aux suggestions de mentions. Le moteur, lui,
 * les a fermés, et en renverra l’état complet à la réouverture.
 *
 * Avant, chacun gardait tout ce qui avait été chargé, historique remonté compris, jusqu’à la
 * déconnexion. Désormais, seuls les fils de `recent` (ouverts d’abord, puis du plus récemment
 * visité au plus ancien) restent entiers, à concurrence de {@link RECENT_TIMELINES}. Les autres
 * gardent leurs {@link TIMELINE_TAIL} derniers messages.
 *
 * Rend les fils raccourcis, ou `null` si rien ne change.
 */
export function trimTimelines(
  timelines: Record<string, TimelineState>,
  recent: readonly string[],
): Record<string, TimelineState> | null {
  const kept = new Set(recent.slice(0, RECENT_TIMELINES));
  let next: Record<string, TimelineState> | null = null;
  for (const [key, timeline] of Object.entries(timelines)) {
    if (kept.has(key) || timeline.items.length <= TIMELINE_TAIL) continue;
    next ??= { ...timelines };
    // Le début du canal et le message visé (#614) ne sont plus parmi les messages gardés.
    next[key] = { ...timeline, items: timeline.items.slice(-TIMELINE_TAIL), atStart: false, focus: null };
  }
  return next;
}

/**
 * Le moteur renvoie tous les messages d’un fil à chaque changement : une page d’historique, un
 * message reçu, une réaction. Ceux qui n’ont pas changé gardent ici leur objet d’avant : leur
 * ligne (`MessageItem`) n’est alors pas refaite (#1489).
 */
export function keepUnchanged(previous: readonly Message[] | undefined, next: Message[]): Message[] {
  if (!previous?.length) return next;
  const known = new Map(previous.map((m) => [m.id, m]));
  return next.map((m) => {
    const before = known.get(m.id);
    return before && same(before, m) ? before : m;
  });
}

/**
 * Même contenu, champ par champ, listes et objets compris : un champ ajouté plus tard à
 * `Message` est donc comparé sans rien changer ici. S’arrête à la première différence.
 */
function same(a: unknown, b: unknown): boolean {
  if (Object.is(a, b)) return true;
  if (typeof a !== "object" || typeof b !== "object" || a === null || b === null) return false;
  if (Array.isArray(a) !== Array.isArray(b)) return false;
  const [left, right] = [a as Record<string, unknown>, b as Record<string, unknown>];
  const keys = Object.keys(left);
  return keys.length === Object.keys(right).length && keys.every((key) => key in right && same(left[key], right[key]));
}

/** Le fil `key` vient d’être ouvert : en tête des visites, sans doublon. */
export function visitedFirst(visited: readonly string[], key: string): string[] {
  return [key, ...visited.filter((k) => k !== key)].slice(0, RECENT_TIMELINES);
}
