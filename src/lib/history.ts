// Précédent et Suivant entre les canaux ouverts : les boutons de la barre du haut (Mac), et
// ⌘[ / ⌘] (Alt ← / Alt → sous Windows et Linux), comme dans Mattermost (#740).

import { useEffect, useSyncExternalStore } from "react";
import { getState, openChannel, useStore } from "./store";

/** Canaux ouverts, dans l'ordre, et la position actuelle dans cette liste. */
const visited: string[] = [];
let at = -1;
let version = 0;
const listeners = new Set<() => void>();

function changed() {
  version += 1;
  for (const listener of listeners) listener();
}

/** Retient le canal ouvert, s'il ne vient pas de Précédent ou Suivant. */
export function recordChannel(channelId: string) {
  // Précédent et Suivant ont déjà placé `at` sur le canal qu'ils ouvrent.
  if (visited[at] === channelId) return;
  visited.splice(at + 1, visited.length, channelId);
  at = visited.length - 1;
  changed();
}

/** Fin de session : l'historique repart de zéro. */
export function clearHistory() {
  visited.length = 0;
  at = -1;
  changed();
}

/** Ouvre le canal précédent (-1) ou suivant (1). Un canal quitté entre-temps est sauté. */
export function stepHistory(step: 1 | -1): boolean {
  const known = new Set(getState().channels.map((c) => c.id));
  let i = at + step;
  while (i >= 0 && i < visited.length && !known.has(visited[i])) i += step;
  if (i < 0 || i >= visited.length) return false;
  at = i;
  void openChannel(visited[i], true);
  changed();
  return true;
}

/** Suit les canaux ouverts pendant la session : une fois, dans l'app du bureau. */
export function useChannelHistory() {
  const ready = useStore((s) => s.session.kind === "ready");
  const channelId = useStore((s) => (s.view === "channel" ? s.channelId : null));
  useEffect(() => {
    if (!ready) clearHistory();
  }, [ready]);
  useEffect(() => {
    if (ready && channelId) recordChannel(channelId);
  }, [ready, channelId]);
}

/** Pour les boutons : y a-t-il un canal avant, ou après ? */
export function useHistoryState(): { canBack: boolean; canForward: boolean } {
  useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    () => version,
  );
  return { canBack: at > 0, canForward: at < visited.length - 1 };
}
