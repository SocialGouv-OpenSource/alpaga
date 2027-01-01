// Ce que l’on tire des fils connus : la liste, la pastille, les équipes où un fil attend (#1643).

import { useMemo, type ReactNode } from "react";
import { getState, OTHER_TEAM, threadsTeam, useStore, type State } from "../lib/store";
import { sentence } from "./ui";

/**
 * `read` sur l’état du store, recalculé seulement quand les fils ou l’équipe ouverte ont changé.
 * `read` est une fonction du module, pas une fonction écrite dans le composant.
 */
export function useThreads<T>(read: (s: State) => T): T {
  const timelines = useStore((s) => s.timelines);
  const teams = useStore((s) => s.teams);
  const channels = useStore((s) => s.channels);
  const participated = useStore((s) => s.participated);
  const threadsRead = useStore((s) => s.threadsRead);
  const filter = useStore((s) => s.threadsFilter);
  const teamId = useStore((s) => s.teamId);
  return useMemo(
    () => read(getState()),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [read, teams, timelines, channels, participated, threadsRead, filter, teamId],
  );
}

/**
 * Où sont les fils affichés : « dans l’équipe Projet Atlas », le nom d’une équipe étant écrit par
 * d’autres. `null` avec une seule équipe : la liste a tous les fils, rien n’est à préciser.
 */
export function useThreadsPlace(): ReactNode {
  const team = useThreads(threadsTeam);
  if (!team) return null;
  return team.id === OTHER_TEAM ? "dans vos canaux hors équipe" : sentence`dans l’équipe ${team.name}`;
}

/** Aucun fil à montrer (#1643) : la vue vide dit de quelle équipe, et où sont les autres fils. */
export function noThreads(place: ReactNode, mine: boolean): ReactNode {
  const none = place ? sentence`Aucun fil pour l’instant ${place}` : "Aucun fil pour l’instant";
  const next = mine
    ? sentence`${none} : répondez dans un fil, il apparaîtra ici.`
    : sentence`${none}. Ouvrez un canal : ses fils apparaîtront ici.`;
  return place ? sentence`${next} Pour voir les fils d’une autre équipe, ouvrez cette équipe.` : next;
}
