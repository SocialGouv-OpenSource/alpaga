// Ce que l’on tire des fils connus : la liste, la pastille, les équipes où un fil attend (#1643).

import { useEffect, useMemo, useRef, type ReactNode } from "react";
import { plural } from "../lib/format";
import {
  announce,
  getState,
  OTHER_TEAM,
  searchAllThreads,
  threadRooms,
  threadRoomsMissing,
  threadsTeam,
  useStore,
  type State,
} from "../lib/store";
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
  const allThreads = useStore((s) => s.allThreads);
  const threadsRead = useStore((s) => s.threadsRead);
  const threadFollows = useStore((s) => s.threadFollows);
  const filter = useStore((s) => s.threadsFilter);
  const teamId = useStore((s) => s.teamId);
  return useMemo(
    () => read(getState()),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [read, teams, timelines, channels, participated, allThreads, threadsRead, threadFollows, filter, teamId],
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

/**
 * Aucun fil à montrer (#1643) : la vue vide dit de quelle équipe, et où sont les autres fils.
 * `missing` : la phrase des canaux que le serveur a refusés, à la suite.
 */
export function noThreads(place: ReactNode, mine: boolean, missing: string | null): ReactNode {
  const none = noThreadsHere(place, mine);
  return missing ? sentence`${none} ${missing}` : none;
}

function noThreadsHere(place: ReactNode, mine: boolean): ReactNode {
  // « Tous les fils » : la recherche se fait seule (#1644), il n’y a rien à faire de plus.
  if (!mine) return sentence`Aucun fil trouvé ${place ?? "dans vos canaux"}.`;
  const next = place
    ? sentence`Aucun fil pour l’instant ${place} : répondez dans un fil, il apparaîtra ici.`
    : "Aucun fil pour l’instant : répondez dans un fil, il apparaîtra ici.";
  return place ? sentence`${next} Pour voir les fils d’une autre équipe, ouvrez cette équipe.` : next;
}

/**
 * « Tous les fils » affiché : demande au serveur ceux de l’équipe ouverte (#1644), et de nouveau
 * quand on change d’équipe ou qu’un canal y arrive. Rien n’est demandé sous « Mes fils ».
 */
export function useAllThreads(shown: boolean) {
  // L’ordre ne sert qu’à reconnaître la même liste : identifiants comparés tels quels.
  const rooms = useStore((s) => (shown ? threadRooms(s).sort((a, b) => (a < b ? -1 : 1)).join("\n") : ""));
  useEffect(() => {
    if (rooms) void searchAllThreads(rooms.split("\n"));
  }, [rooms]);
}

/**
 * La recherche finie, des canaux que le serveur n’a pas laissé lire : la liste le dit, au lieu de
 * sembler complète. La phrase arrive après coup : elle est dite une fois aux lecteurs d’écran.
 */
export function useThreadsMissing(filter: "mine" | "all", loading: boolean): string | null {
  const count = useStore((s) => (loading ? 0 : threadRoomsMissing(s, filter)));
  const missing = count
    ? `Alpaga n’a pas pu chercher dans ${plural(count, "canal", "canaux")} : des fils peuvent manquer.`
    : null;
  const searching = useRef(loading);
  useEffect(() => {
    if (searching.current && !loading && missing) announce(missing);
    searching.current = loading;
  }, [loading, missing]);
  return missing;
}
