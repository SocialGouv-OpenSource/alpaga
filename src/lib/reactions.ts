// Réagir à un message (#299), comme dans Mattermost : les réactions rapides sont les emojis
// récents d’abord, puis ceux de tous les jours. Trois dans la barre d’actions du bureau,
// six dans la feuille d’actions du téléphone.

import { useMemo, useSyncExternalStore } from "react";
import { recentEmoji, rememberEmoji } from "./emoji";
import { frenchList, needsIsolation, stripBidiControls } from "./format";
import { react, type State } from "./store";
import type { Message, Reaction, ReactionSender } from "./types";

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

/** L’identifiant du compte ouvert, pour reconnaître « vous » parmi ceux qui ont réagi. */
export const myUserId = (s: State): string | null => ("userId" in s.session ? s.session.userId : null);

/**
 * Qui a réagi (#300) : les autres, dans l’ordre de leurs réactions, puis vous, puis le
 * nombre de ceux que le moteur ne nomme pas (au-delà des 50 premiers).
 */
export function reactors(r: Reaction, me: string | null): { others: ReactionSender[]; mine: boolean; unnamed: number } {
  const others = r.senders.filter((s) => s.userId !== me);
  // Votre réaction peut venir après les 50 premières : `mine` la compte quand même.
  const mine = r.mine || r.senders.some((s) => s.userId === me);
  return { others, mine, unnamed: Math.max(0, r.count - others.length - (mine ? 1 : 0)) };
}

/** « 12 autres », sans retour à la ligne entre le nombre et le mot. */
const count = (n: number, one: string, many: string) => `${n}\u00a0${n > 1 ? many : one}`;

/**
 * Un nom dans la phrase (#379). L’infobulle est du texte brut, sans `<bdi>` : le nom perd
 * ses contrôles du sens d’écriture, puis il est isolé (U+2068 à U+2069) s’il peut encore
 * déranger l’ordre de la phrase (lettres arabes, hébraïques…). Vide une fois nettoyé, il
 * laisse la place à l’identifiant.
 */
function inSentence(sender: ReactionSender): string {
  const name = stripBidiControls(sender.name).trim() || sender.userId;
  return needsIsolation(name) ? `\u2068${name}\u2069` : name;
}

/**
 * Noms dans la phrase, au plus. Au-delà, l’infobulle serait trop haute, et le lecteur
 * d’écran lirait tous les noms à chaque focus sur la réaction. La feuille du téléphone
 * garde la liste entière.
 */
const NAMED = 10;

/**
 * « Marie Lefèvre, Karim Benali et vous avez réagi avec 👍 » : infobulle, lecteur d’écran.
 * Dix noms au plus, puis « vous », puis « et 38 autres ».
 */
export function reactorsText(r: Reaction, me: string | null): string {
  const { others, mine, unnamed } = reactors(r, me);
  const items = others.slice(0, NAMED).map(inSentence);
  if (mine) items.push("vous");
  // « et 12 autres » après des noms ; « 3 personnes » si le moteur n’en nomme aucune.
  const rest = unnamed + Math.max(0, others.length - NAMED);
  if (rest > 0) items.push(items.length ? count(rest, "autre", "autres") : count(rest, "personne", "personnes"));
  const verb = mine ? "avez" : others.length + unnamed > 1 ? "ont" : "a";
  const who = frenchList(items);
  return `${who.charAt(0).toUpperCase()}${who.slice(1)} ${verb} réagi avec ${r.key}`;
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

/**
 * Une réaction rapide ou existante : l’ajoute, ou la retire si elle est déjà la vôtre. Le bouton
 * qui garde le focus passe à « activé » : sans lui, `say` le dit aux lecteurs d’écran (#1960).
 */
export function toggleReaction(roomId: string, threadRoot: string | null, m: Message, key: string, say = false) {
  if (!reactedWith(m, key)) remember(key);
  react(roomId, threadRoot, m, key, say);
}

/** Un emoji choisi dans le sélecteur : l’ajoute ; une réaction déjà mise reste. */
export function addReaction(roomId: string, threadRoot: string | null, m: Message, key: string) {
  remember(key);
  if (!reactedWith(m, key)) react(roomId, threadRoot, m, key, true);
}
