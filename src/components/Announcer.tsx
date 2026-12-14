// Annonce aux lecteurs d’écran les messages qui arrivent dans le canal ouvert
// et dans le fil ouvert (RGAA 7.5) : une fois chacun, sans couper la parole.
// Bureau et téléphone.

import { useEffect, useRef, useState } from "react";
import { arrivalPlace, arrivals, arrivalsText, firstLook, type Seen } from "../lib/a11y";
import { getState, tlKey, useStore } from "../lib/store";
import type { Message } from "../lib/types";

type Say = (fresh: Message[], roomId: string, thread: boolean) => void;

/** Suit un fil de messages et passe les nouveaux à `say`. */
function useArrivals(roomId: string | null, threadRoot: string | null, say: Say) {
  const key = roomId ? tlKey(roomId, threadRoot) : null;
  const items = useStore((s) => (key ? s.timelines[key]?.items : undefined));
  const seen = useRef<Seen | null>(null);
  useEffect(() => {
    if (!key || !roomId || !items) {
      seen.current = null;
      return;
    }
    // Premier affichage de ce fil : ce qui est déjà là n’est pas nouveau.
    if (seen.current?.key !== key) {
      seen.current = firstLook(key, items, Date.now());
      return;
    }
    const fresh = arrivals(seen.current, items);
    if (fresh.length) say(fresh, roomId, threadRoot !== null);
  }, [key, roomId, threadRoot, items, say]);
}

interface Line {
  id: number;
  text: string;
}

/** Phrases gardées dans la région : les plus anciennes sont déjà lues. */
const KEEP = 3;
let nextLine = 0;

export function Announcer() {
  const [lines, setLines] = useState<Line[]>([]);
  const channelId = useStore((s) => (s.view === "channel" ? s.channelId : null));
  const thread = useStore((s) => (s.rhs?.kind === "thread" ? s.rhs : null));

  const say = useRef<Say>((fresh, roomId, inThread) => {
    const channel = getState().channels.find((c) => c.id === roomId);
    if (!channel) return;
    const texts = arrivalsText(fresh, arrivalPlace(channel, inThread));
    setLines((old) => [...old, ...texts.map((text) => ({ id: nextLine++, text }))].slice(-KEEP));
  }).current;

  useArrivals(channelId, null, say);
  useArrivals(thread?.roomId ?? null, thread?.rootId ?? null, say);

  // La région existe avant les annonces : un lecteur d’écran ne lit que ce
  // qui s’y ajoute ensuite.
  return (
    <div className="sr-only" role="log" aria-live="polite" aria-label="Messages qui arrivent">
      {lines.map((line) => (
        <p key={line.id}>{line.text}</p>
      ))}
    </div>
  );
}
