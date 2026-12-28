// Mémoire de la page (#703) : les fils des canaux quittés depuis longtemps sont raccourcis.

import type { TimelineState } from "./store";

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
    next[key] = tail(timeline);
  }
  return next;
}

/** Les derniers messages du fil. Le début du canal et le message visé (#614) n’en sont plus. */
function tail(timeline: TimelineState): TimelineState {
  if (timeline.items.length <= TIMELINE_TAIL) return timeline;
  return { ...timeline, items: timeline.items.slice(-TIMELINE_TAIL), atStart: false, focus: null };
}

/**
 * Un canal que le moteur avait fermé se rouvre (#1489) : ses derniers messages gardés
 * s’affichent tout de suite, en attendant sa réponse. Il ne renverra que les plus récents :
 * dessiner tout l’historique remonté ne servirait qu’un instant. `loading` jusqu’à cette
 * réponse : rien ne s’y cherche et rien ne se charge plus haut d’après des messages d’avant.
 */
export const reopened = (timeline: TimelineState): TimelineState => ({ ...tail(timeline), loading: true, error: undefined });

/** Le fil `key` vient d’être ouvert : en tête des visites, sans doublon. */
export function visitedFirst(visited: readonly string[], key: string): string[] {
  return [key, ...visited.filter((k) => k !== key)].slice(0, RECENT_TIMELINES);
}
