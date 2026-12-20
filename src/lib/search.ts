// Recherche dans les messages (#178) : les messages chargés sur l’appareil, filtrés.
// L’index local de tout l’historique viendra de #25 ; la recherche ne dépend pas de lui.

import { fold, plural } from "./format";
import { channelTitle, loadedMessages, teamLabel, type SearchDate, type SearchFilters, type State } from "./store";
import type { Message, SavedMessage, SearchIndex } from "./types";

export interface Hit {
  roomId: string;
  threadRoot: string | null;
  m: Message;
}

/** Au plus autant de résultats dans le panneau : les plus récents. */
export const HIT_LIMIT = 100;

/** Messages où chercher : ni les arrivées et départs, ni ceux qui n’ont pas pu être déchiffrés. */
export const searchable = (m: Message) => m.kind !== "membership" && m.kind !== "utd";

/** Un texte assez long pour chercher : deux caractères au moins. */
export const longEnough = (text: string) => fold(text.trim()).length >= 2;

/** Une recherche à faire : du texte, ou « Mentions de moi ». */
export const hasQuery = (f: SearchFilters) => longEnough(f.text) || f.mentions;

/** « Mentions de moi », sans texte ni autre filtre : la vue Mentions de la colonne. */
export const mentionsOnly = (f: SearchFilters) =>
  f.mentions && !longEnough(f.text) && !f.room && !f.sender && f.date === "all";

const DAY = 24 * 3600 * 1000;

/** Début de la période, en millisecondes ; 0 : depuis toujours. */
export function since(date: SearchDate, now = Date.now()): number {
  if (date === "all") return 0;
  if (date === "today") {
    const d = new Date(now);
    d.setHours(0, 0, 0, 0);
    return d.getTime();
  }
  return now - (date === "week" ? 7 : date === "month" ? 30 : 365) * DAY;
}

export const DATES: { value: SearchDate; label: string }[] = [
  { value: "all", label: "Toutes les dates" },
  { value: "today", label: "Aujourd’hui" },
  { value: "week", label: "7 derniers jours" },
  { value: "month", label: "30 derniers jours" },
  { value: "year", label: "12 derniers mois" },
];

/** Une mention du journal de l’appareil (#629), comme un message chargé. */
function fromJournal(x: SavedMessage): Hit {
  return {
    roomId: x.roomId,
    threadRoot: x.threadRoot,
    m: {
      id: x.key,
      eventId: x.key,
      sender: x.sender,
      senderName: x.senderName,
      senderAvatar: x.senderAvatar ?? null,
      ts: x.ts,
      body: x.body,
      html: null,
      kind: "text",
      attachment: null,
      own: false,
      highlighted: true,
      edited: false,
      reactions: [],
      thread: null,
      sendState: null,
      readers: [],
      readersCount: 0,
    },
  };
}

/**
 * Les messages qui répondent aux filtres, du plus récent au plus ancien. « Mentions de moi »
 * ajoute aux messages chargés le journal des mentions de l’appareil (#629), tous canaux confondus.
 */
export function searchHits(s: State, f: SearchFilters, limit = HIT_LIMIT, now = Date.now()): Hit[] {
  if (!hasQuery(f)) return [];
  const q = longEnough(f.text) ? fold(f.text.trim()) : "";
  const from = since(f.date, now);
  const loaded = loadedMessages(s);
  const known = new Set(loaded.map(({ m }) => m.eventId ?? m.id));
  const journal = f.mentions ? (s.mentionLog ?? []).filter((x) => !known.has(x.key)).map(fromJournal) : [];
  return [...loaded, ...journal]
    .filter(
      ({ roomId, m }) =>
        searchable(m) &&
        (!f.mentions || (m.highlighted && !m.own)) &&
        (!f.room || roomId === f.room) &&
        (!f.sender || m.sender === f.sender) &&
        m.ts >= from &&
        (!q || fold(m.body).includes(q)),
    )
    .sort((a, b) => b.m.ts - a.m.ts)
    .slice(0, limit);
}

/**
 * Nombre de messages trouvés, sous le titre du panneau et dit au lecteur d’écran. Des
 * messages, pas des résultats : le téléphone montre aussi les canaux et les personnes.
 */
export function countLabel(f: SearchFilters, n: number): string {
  if (!hasQuery(f)) return "Tapez au moins deux caractères";
  if (n === 0) return "Aucun message";
  if (n >= HIT_LIMIT) return `Les ${HIT_LIMIT} messages les plus récents`;
  return plural(n, "message", "messages");
}

/** Ce que la recherche couvre, selon l’état de l’index (#25). */
export function indexLabel(index: SearchIndex, demo: boolean): string {
  if (index.kind === "ready") return "Tout l’historique, salons chiffrés compris, est indexé sur cet appareil.";
  if (index.kind === "building")
    return `Indexation de l’historique : ${index.progress} %. En attendant, la recherche porte sur les messages déjà chargés.`;
  return demo
    ? "Recherche locale sur cet appareil, salons chiffrés compris."
    : "Recherche locale dans les messages déjà chargés sur cet appareil, salons chiffrés compris. L’index de tout l’historique arrive bientôt.";
}

/** Un extrait d’au plus `room` caractères autour du premier passage trouvé. */
export function snippet(text: string, query: string, room = 80): string {
  const flat = text.replace(/\s+/g, " ").trim();
  if (flat.length <= room) return flat;
  const q = fold(query.trim());
  const at = q ? fold(flat).indexOf(q) : -1;
  let start = at < 0 ? 0 : Math.max(0, at - Math.floor((room - q.length) / 3));
  // Au début d’un mot, si le passage trouvé n’en souffre pas.
  const space = start > 0 ? flat.indexOf(" ", start) : -1;
  if (space >= 0 && space < at && space - start < 15) start = space + 1;
  const end = Math.min(flat.length, start + room);
  return `${start > 0 ? "…" : ""}${flat.slice(start, end).trim()}${end < flat.length ? "…" : ""}`;
}

/** Proximité d’un nom avec ce qui est tapé (déjà replié) : 3 au début, 2 au début d’un mot, 1 ailleurs. */
export function nameScore(name: string, q: string): number {
  if (!q) return 1;
  const n = fold(name);
  if (n.startsWith(q)) return 3;
  if (n.split(/[\s\-_.,]+/).some((w) => w.startsWith(q))) return 2;
  return n.includes(q) ? 1 : 0;
}

/** Filtre « Dans » : les canaux rejoints, groupés par équipe. */
export function roomGroups(s: State): { label: string; rooms: { id: string; title: string }[] }[] {
  const groups = new Map<string, { id: string; title: string }[]>();
  for (const c of s.channels) {
    if (c.invited) continue;
    const label = teamLabel(s, c);
    const list = groups.get(label) ?? [];
    list.push({ id: c.id, title: channelTitle(c) });
    groups.set(label, list);
  }
  return [...groups.entries()]
    .sort(([a], [b]) => a.localeCompare(b, "fr"))
    .map(([label, rooms]) => ({ label, rooms: rooms.sort((a, b) => a.title.localeCompare(b.title, "fr")) }));
}

/** Filtre « De » : les auteurs des messages chargés, par nom. */
export function senders(s: State): { id: string; name: string }[] {
  const names = new Map<string, string>();
  for (const { m } of loadedMessages(s)) if (searchable(m) && !names.has(m.sender)) names.set(m.sender, m.senderName);
  return [...names.entries()]
    .map(([id, name]) => ({ id, name }))
    .sort((a, b) => a.name.localeCompare(b.name, "fr"));
}
