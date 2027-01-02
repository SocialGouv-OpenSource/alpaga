// Recherche dans les messages (#178) : les messages chargés sur l’appareil, filtrés.
// L’index local de tout l’historique viendra de #25 ; la recherche ne dépend pas de lui.

import { fold, plural } from "./format";
import { channelTitle, indexKey, loadedMessages, teamLabel, type SearchDate, type SearchFilters, type State } from "./store";
import type { Attachment, Message, SavedMessage, SearchIndex } from "./types";

export interface Hit {
  roomId: string;
  threadRoot: string | null;
  m: Message;
}

/** Au plus autant de résultats dans le panneau : les plus récents. */
export const HIT_LIMIT = 100;

/** Messages où chercher : ni les arrivées et départs, ni ceux qui n’ont pas pu être déchiffrés. */
export const searchable = (m: Message) => m.kind !== "membership" && m.kind !== "utd";

/** Le texte où chercher : celui du message, et le nom de son fichier (#1829), que sa légende peut cacher. */
const searchedText = (m: Message) => (m.attachment ? `${m.body}\n${m.attachment.name}` : m.body);

/** Ce que montre un résultat : pour un fichier, son nom puis sa légende. */
export const shownText = (m: Message) =>
  !m.attachment ? m.body : m.body && m.body !== m.attachment.name ? `${m.attachment.name} · ${m.body}` : m.attachment.name;

/** Un texte assez long pour chercher : deux caractères au moins. */
export const longEnough = (text: string) => fold(text.trim()).length >= 2;

// ------------------------------------------------------------ filtres tapés (#670)

/** Filtres qu’on tape dans le champ, comme dans Mattermost. */
export type FilterPrefix = "de" | "dans" | "avant" | "après" | "le";

const PREFIXES: Record<string, FilterPrefix> = {
  de: "de",
  dans: "dans",
  avant: "avant",
  "après": "après",
  apres: "après",
  le: "le",
};

/** Un filtre dans le texte : `de:jeanne`, `dans:"compte rendu"`, `avant:2026-12-01`. */
const TOKEN = /(^|\s)(de|dans|avant|apr[eè]s|le):("[^"]*"?|\S*)/gi;

export interface TypedFilter {
  prefix: FilterPrefix;
  value: string;
}

/** Le texte en morceaux : les filtres, les expressions entre guillemets, et les mots. */
export function parseQuery(text: string): { filters: TypedFilter[]; terms: string[] } {
  const filters: TypedFilter[] = [];
  const rest = text.replace(TOKEN, (_all, space: string, prefix: string, value: string) => {
    filters.push({ prefix: PREFIXES[prefix.toLowerCase()], value: value.replace(/"/g, "").trim() });
    return space;
  });
  const terms: string[] = [];
  const words = rest.replace(/"([^"]*)"?/g, (_all, phrase: string) => {
    if (phrase.trim()) terms.push(fold(phrase.trim()));
    return " ";
  });
  for (const word of words.split(/\s+/)) if (word) terms.push(fold(word));
  return { filters, terms };
}

/** Le filtre en cours de frappe, au bout du texte : de quoi proposer des suggestions. */
export function filterBeingTyped(text: string): (TypedFilter & { start: number }) | null {
  const match = /(^|\s)(de|dans|avant|apr[eè]s|le):("[^"]*|\S*)$/i.exec(text);
  if (!match) return null;
  const start = match.index + match[1].length;
  return { prefix: PREFIXES[match[2].toLowerCase()], value: match[3].replace(/"/g, ""), start };
}

/** Le texte sans le filtre en cours de frappe, une fois choisi dans les suggestions. */
export const withoutTyped = (text: string, start: number) => text.slice(0, start).trimEnd();

/** Les mots et expressions, sans les filtres : de quoi surligner dans les résultats. */
export function queryText(text: string): string {
  return parseQuery(text).terms.join(" ");
}

/** Un jour, en AAAA-MM-JJ : tapé ainsi, en JJ/MM/AAAA, « aujourd’hui » ou « hier ». */
export function parseDay(value: string, now = Date.now()): string | null {
  const v = fold(value.trim());
  const iso = (d: Date) =>
    `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
  if (v === "aujourd'hui" || v === "aujourd’hui" || v === "aujourdhui") return iso(new Date(now));
  if (v === "hier") {
    const d = new Date(now);
    d.setDate(d.getDate() - 1);
    return iso(d);
  }
  let m = /^(\d{4})-(\d{1,2})-(\d{1,2})$/.exec(v);
  if (m) return valid(+m[1], +m[2], +m[3]) ? iso(new Date(+m[1], +m[2] - 1, +m[3])) : null;
  m = /^(\d{1,2})\/(\d{1,2})\/(\d{4})$/.exec(v);
  if (m) return valid(+m[3], +m[2], +m[1]) ? iso(new Date(+m[3], +m[2] - 1, +m[1])) : null;
  return null;
}

function valid(year: number, month: number, day: number): boolean {
  const d = new Date(year, month - 1, day);
  return d.getFullYear() === year && d.getMonth() === month - 1 && d.getDate() === day;
}

/** Minuit, heure de l’appareil, du jour AAAA-MM-JJ. */
export function dayStart(day: string): number {
  const [y, m, d] = day.split("-").map(Number);
  return new Date(y, m - 1, d).getTime();
}

/** Minuit du lendemain. */
const dayEnd = (day: string) => {
  const d = new Date(dayStart(day));
  d.setDate(d.getDate() + 1);
  return d.getTime();
};

/** Les filtres du panneau, plus ceux tapés dans le champ (une personne, un canal par leur nom). */
interface Criteria {
  terms: string[];
  senders: ((m: Message) => boolean)[];
  rooms: ((roomId: string) => boolean)[];
  from: number;
  until: number;
}

function criteria(s: State, f: SearchFilters, now: number): Criteria {
  const { filters, terms } = parseQuery(f.text);
  const c: Criteria = { terms, senders: [], rooms: [], from: since(f.date, now), until: Infinity };
  const day = (d: string | null) => (d ? d : null);
  const range = (before: string | null, after: string | null, on: string | null) => {
    if (before) c.until = Math.min(c.until, dayStart(before));
    if (after) c.from = Math.max(c.from, dayEnd(after));
    if (on) {
      c.from = Math.max(c.from, dayStart(on));
      c.until = Math.min(c.until, dayEnd(on));
    }
  };
  range(day(f.before), day(f.after), day(f.on));
  if (f.sender) c.senders.push((m) => m.sender === f.sender);
  if (f.room) c.rooms.push((roomId) => roomId === f.room);
  for (const { prefix, value } of filters) {
    const v = fold(value.replace(/^[@#]/, ""));
    if (!v) continue;
    if (prefix === "de") c.senders.push((m) => fold(m.senderName).includes(v) || fold(m.sender).includes(v));
    else if (prefix === "dans") {
      // Avec les canaux remplacés (#1139) : leurs messages d’avant portent le même nom.
      const ids = new Set(
        [...(s.channels ?? []), ...(s.replaced ?? [])].filter((ch) => fold(ch.name).includes(v) || ch.id === value).map((ch) => ch.id),
      );
      c.rooms.push((roomId) => ids.has(roomId) || roomId === value);
    } else {
      const d = parseDay(value, now);
      if (!d) continue;
      range(prefix === "avant" ? d : null, prefix === "après" ? d : null, prefix === "le" ? d : null);
    }
  }
  return c;
}

/** Une recherche à faire : du texte, un filtre, ou « Mentions de moi ». */
export function hasQuery(f: SearchFilters): boolean {
  const { filters, terms } = parseQuery(f.text);
  return (
    longEnough(terms.join(" ")) ||
    filters.some((x) => x.value) ||
    f.mentions ||
    Boolean(f.room || f.sender || f.before || f.after || f.on)
  );
}

/** « Mentions de moi », sans texte ni autre filtre : la vue Mentions de la colonne. */
export const mentionsOnly = (f: SearchFilters) =>
  f.mentions && !f.text.trim() && !f.room && !f.sender && f.date === "all" && !f.before && !f.after && !f.on;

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

/**
 * Un message gardé sur l’appareil, comme un message chargé : une mention du journal (#629),
 * ou un résultat de l’index (#672).
 */
function fromSaved(x: SavedMessage & { attachment?: Attachment | null }, highlighted: boolean): Hit {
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
      kind: x.attachment ? "file" : "text",
      attachment: x.attachment ?? null,
      own: false,
      highlighted,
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
 * Les messages qui répondent aux filtres, du plus récent au plus ancien. Aux messages chargés
 * s’ajoutent, sans doublon, les résultats de l’index de l’appareil pour ces mots (#672), et
 * pour « Mentions de moi » le journal des mentions de l’appareil (#629), tous canaux confondus.
 * Les filtres valent pour tous.
 */
export function searchHits(s: State, f: SearchFilters, limit = HIT_LIMIT, now = Date.now()): Hit[] {
  if (!hasQuery(f)) return [];
  // Chaque mot et chaque expression entre guillemets doit y être ; les filtres tapés s’ajoutent à ceux du panneau (#670).
  const c = criteria(s, f, now);
  const loaded = loadedMessages(s);
  const known = new Set(loaded.map(({ m }) => m.eventId ?? m.id));
  const journal = f.mentions ? (s.mentionLog ?? []).filter((x) => !known.has(x.key)) : [];
  journal.forEach((x) => known.add(x.key));
  const indexed = s.indexHits?.key === indexKey(queryText(f.text), f.room, f.files) ? s.indexHits.hits : [];
  const fromIndex = indexed.filter((x) => !known.has(x.key));
  return [...loaded, ...journal.map((x) => fromSaved(x, true)), ...fromIndex.map((x) => fromSaved(x, false))]
    .filter(({ roomId, m }) => {
      if (!searchable(m) || (f.mentions && !(m.highlighted && !m.own))) return false;
      if (f.files && !m.attachment) return false;
      if (m.ts < c.from || m.ts >= c.until) return false;
      if (!c.rooms.every((ok) => ok(roomId)) || !c.senders.every((ok) => ok(m))) return false;
      const body = c.terms.length ? fold(searchedText(m)) : "";
      return c.terms.every((term) => body.includes(term));
    })
    .sort((a, b) => b.m.ts - a.m.ts)
    .slice(0, limit);
}

/**
 * L’index s’est arrêté avant la fin (#1829) : trop de messages contiennent ces mots, et ce qui est
 * montré n’est pas tout. Les autres filtres (« De », « Date », ceux qu’on tape) trient après lui :
 * seuls un mot de plus ou le canal de « Dans » le font aller plus loin.
 */
export function stoppedShort(s: Pick<State, "indexHits">, f: SearchFilters, n: number): boolean {
  const asked = s.indexHits?.key === indexKey(queryText(f.text), f.room, f.files);
  // À la limite d’affichage, le nombre dit déjà « les plus récents ».
  return hasQuery(f) && asked && !!s.indexHits?.partial && n < HIT_LIMIT;
}

/** Ce que l’on peut faire quand la recherche s’est arrêtée avant la fin. */
export function stoppedLabel(f: SearchFilters): string {
  const advice = f.room ? "Ajoutez un mot." : "Ajoutez un mot, ou choisissez un canal avec « Dans ».";
  return `La recherche s’est arrêtée avant la fin : trop de messages contiennent ce texte, et seuls les plus récents ont été lus. ${advice}`;
}

/**
 * Nombre de messages (ou de fichiers) trouvés, sous le titre du panneau et dit au lecteur d’écran. Des
 * messages, pas des résultats : le téléphone montre aussi les canaux et les personnes.
 */
export function countLabel(f: SearchFilters, n: number, partial = false): string {
  if (!hasQuery(f)) return "Tapez au moins deux caractères";
  const [one, many] = f.files ? ["fichier", "fichiers"] : ["message", "messages"];
  if (partial) return `${n === 0 ? `Aucun ${one}` : plural(n, one, many)} · recherche incomplète`;
  if (n === 0) return `Aucun ${one}`;
  if (n >= HIT_LIMIT) return `Les ${HIT_LIMIT} ${many} les plus récents`;
  return plural(n, one, many);
}

/** Ce que la recherche couvre, selon l’état de l’index de l’appareil (#25, #672). */
export function indexLabel(index: SearchIndex, demo: boolean): string {
  if (index.kind === "ready" || index.kind === "updating") {
    const covers =
      "Recherche dans l’index de cet appareil : environ trois mois d’historique, plus tout ce qu’il a reçu, salons chiffrés compris.";
    return index.kind === "ready"
      ? covers
      : `${covers} Les messages reçus pendant qu’Alpaga était fermé s’y ajoutent peu à peu.`;
  }
  if (index.kind === "building") {
    const done = index.progress === undefined ? "en cours" : `${index.progress} %`;
    return `Indexation de l’historique ${done}. En attendant, la recherche porte sur les messages déjà indexés ou chargés.`;
  }
  if (index.kind === "unavailable")
    return "Index de l’historique indisponible sur cet appareil : la recherche porte sur les messages chargés ou reçus depuis l’ouverture d’Alpaga, salons chiffrés compris.";
  return demo
    ? "Recherche locale sur cet appareil, salons chiffrés compris."
    : "Recherche dans les messages déjà chargés sur cet appareil, salons chiffrés compris.";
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
