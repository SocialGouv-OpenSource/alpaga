// Canaux en commun avec une personne (#1815), dans sa fiche, au bureau comme au téléphone.
// L’appareil répond tout de suite, avec ce qu’il connaît. Il n’a pas les membres de tous les
// canaux : la fiche le dit, et ne les demande au serveur que sur un clic.

import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { focusIsLost } from "../lib/focus";
import { plural } from "../lib/format";
import { byName, inTeam, openChannel, sharedRooms, useStore } from "../lib/store";
import type { SharedRooms } from "../lib/types";
import { ChannelIcon, isolated } from "./ui";

export interface SharedChannelsState {
  /** `undefined` pendant la lecture, null si elle a échoué. */
  found: SharedRooms | null | undefined;
  /** Le serveur a déjà été interrogé : ce qui reste incertain n’a pas répondu. */
  asked: boolean;
  asking: boolean;
  /** Demande au serveur les membres des canaux incertains. */
  complete: () => void;
}

/** Canaux en commun avec `userId`, lus à l’ouverture de sa fiche. */
export function useSharedChannels(userId: string): SharedChannelsState {
  const [read, setRead] = useState<{ userId: string; found: SharedRooms | null; asked: boolean } | null>(null);
  const [asking, setAsking] = useState(false);
  const shown = useRef(userId);
  useEffect(() => {
    shown.current = userId;
    setAsking(false);
    const done = (found: SharedRooms | null) => shown.current === userId && setRead({ userId, found, asked: false });
    sharedRooms(userId).then(done, () => done(null));
    return () => {
      shown.current = "";
    };
  }, [userId]);

  const current = read?.userId === userId ? read : null;
  const complete = () => {
    const known = current?.found;
    if (!known || asking) return;
    setAsking(true);
    const done = (more: SharedRooms) => {
      if (shown.current !== userId) return;
      setRead({ userId, found: { roomIds: [...known.roomIds, ...more.roomIds], unsure: more.unsure }, asked: true });
      setAsking(false);
    };
    sharedRooms(userId, known.unsure).then(done, () => done({ roomIds: [], unsure: known.unsure }));
  };
  return { found: current ? current.found : undefined, asked: !!current?.asked, asking, complete };
}

export function SharedChannels({ shared, onOpen }: { shared: SharedChannelsState; onOpen: () => void }) {
  const { found, asked, asking, complete } = shared;
  const channels = useStore((s) => s.channels);
  const teams = useStore((s) => s.teams);
  const teamId = useStore((s) => s.teamId);
  const list = found ? channels.filter((c) => found.roomIds.includes(c.id)).sort(byName) : [];
  const unsure = found?.unsure.length ?? 0;

  // Liste complète, le bouton disparaît : le focus passe au titre au lieu de se perdre (RGAA 12.8).
  const title = useRef<HTMLHeadingElement>(null);
  const wasAsking = useRef(false);
  useLayoutEffect(() => {
    if (wasAsking.current && !asking && focusIsLost()) title.current?.focus({ preventScroll: true });
    wasAsking.current = asking;
  }, [asking]);

  const open = (roomId: string) => {
    onOpen();
    void openChannel(roomId, true);
  };

  return (
    <div className="person-card-field">
      <h3 ref={title} className="person-card-label person-card-shared-title" tabIndex={-1}>
        Canaux en commun{list.length > 0 && ` (${list.length})`}
      </h3>
      {found === undefined ? (
        <span className="person-card-muted">Recherche…</span>
      ) : found === null ? (
        <span className="person-card-muted">La liste n’a pas pu être lue.</span>
      ) : (
        <>
          {list.length > 0 ? (
            <ul className="person-card-channels">
              {list.map((c) => {
                const team = inTeam(c, teamId) ? undefined : teams.find((t) => c.teamIds.includes(t.id))?.name;
                return (
                  <li key={c.id}>
                    <button type="button" className="person-card-channel" onClick={() => open(c.id)}>
                      <ChannelIcon channel={c} />
                      <span className="person-card-channel-name">{isolated(c.name)}</span>
                      {team && <span className="person-card-muted person-card-channel-team">{isolated(team)}</span>}
                    </button>
                  </li>
                );
              })}
            </ul>
          ) : (
            <span className="person-card-muted">{unsure ? "Aucun connu sur cet appareil." : "Aucun"}</span>
          )}
          {unsure > 0 && (
            <div className="person-card-unsure">
              <span className="person-card-muted">
                {asked
                  ? `${plural(unsure, "canal n’a pas répondu", "canaux n’ont pas répondu")} : la liste est peut-être incomplète.`
                  : `Liste peut-être incomplète : les membres de ${plural(unsure, "canal", "canaux")} ne sont pas tous connus sur cet appareil.`}
              </span>
              <button type="button" className="btn-link" aria-disabled={asking} onClick={complete}>
                {asking ? "Recherche…" : asked ? "Réessayer" : "Compléter la liste"}
              </button>
            </div>
          )}
        </>
      )}
      {(unsure > 0 || asked) && (
        <span className="sr-only" role="status">
          {asked && !asking ? plural(list.length, "canal en commun", "canaux en commun") : ""}
        </span>
      )}
    </div>
  );
}
