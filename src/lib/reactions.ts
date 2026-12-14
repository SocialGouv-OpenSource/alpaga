// Réagir à un message (#299), comme dans Mattermost : les réactions rapides sont les emojis
// récents d’abord, puis ceux de tous les jours. Trois dans la barre d’actions du bureau,
// six dans la feuille d’actions du téléphone.

import { useMemo, useSyncExternalStore } from "react";
import { recentEmoji, rememberEmoji } from "./emoji";
import { react } from "./store";
import type { Message } from "./types";

/** Les réactions de tous les jours, après les récents. */
export const DEFAULT_REACTIONS: readonly string[] = ["👍", "❤️", "😂", "🎉", "👀", "✅"];

/** Sans le sélecteur de variante (U+FE0F) : ❤ et ❤️ sont la même réaction. */
export const sameReaction = (a: string, b: string) => a.replace(/\uFE0F/g, "") === b.replace(/\uFE0F/g, "");

/** La réaction `key` est-elle déjà la vôtre ? */
export const reactedWith = (m: Message, key: string) => m.reactions.some((r) => r.mine && sameReaction(r.key, key));

/** Le nom d’une réaction pour le lecteur d’écran : l’emoji, le nombre et « vous ». */
export function reactionLabel(key: string, count: number, mine: boolean): string {
  if (!mine) return `${key} : ${count} ${count > 1 ? "personnes" : "personne"}`;
  if (count <= 1) return `${key} : vous`;
  return `${key} : vous et ${count - 1} ${count > 2 ? "autres personnes" : "autre personne"}`;
}

/** Les `count` réactions rapides : les emojis récents, puis ceux de tous les jours, sans doublon. */
export function quickReactions(count: number, recents: readonly string[] = recentEmoji()): string[] {
  const keys: string[] = [];
  for (const key of [...recents, ...DEFAULT_REACTIONS]) {
    if (keys.length === count) break;
    if (!keys.some((k) => sameReaction(k, key))) keys.push(key);
  }
  return keys;
}

// Les barres d’actions suivent les récents : une réaction mise passe en tête partout.
const listeners = new Set<() => void>();
let version = 0;
const subscribe = (listener: () => void) => {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
};

/** Les réactions rapides, à jour après chaque réaction. */
export function useQuickReactions(count: number): string[] {
  const current = useSyncExternalStore(subscribe, () => version);
  return useMemo(() => quickReactions(count), [count, current]);
}

function remember(key: string) {
  rememberEmoji(key);
  version += 1;
  for (const listener of listeners) listener();
}

/** Une réaction rapide ou existante : l’ajoute, ou la retire si elle est déjà la vôtre. */
export function toggleReaction(roomId: string, threadRoot: string | null, m: Message, key: string) {
  if (!reactedWith(m, key)) remember(key);
  react(roomId, threadRoot, m, key);
}

/** Un emoji choisi dans le sélecteur : l’ajoute ; une réaction déjà mise reste. */
export function addReaction(roomId: string, threadRoot: string | null, m: Message, key: string) {
  remember(key);
  if (!reactedWith(m, key)) react(roomId, threadRoot, m, key);
}
