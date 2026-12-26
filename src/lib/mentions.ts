// Mentions dans la zone de saisie, comme dans Element : « @Prénom Nom » dans le
// texte, un lien matrix.to dans le HTML envoyé et le champ m.mentions, qui
// notifie la personne (et tout le canal pour « @room »).

import { fold, withoutOrganisation } from "./format";
import { nameFromId, parsePermalink } from "./permalinks";
import type { OutgoingMentions } from "./types";

/** Mention choisie dans la liste : son texte dans la zone de saisie et la personne visée. */
export interface MentionRef {
  /** « @Prénom Nom », tel qu’inséré. */
  label: string;
  userId: string;
}

/** Texte inséré pour une personne : son nom, sans le « [Organisation] » que Tchap y ajoute. */
export function mentionLabel(name: string): string {
  return `@${withoutOrganisation(name) || name.trim()}`;
}

/** Lien d’une personne, comme ceux d’Element : Tchap et Element en font une pastille. */
export const userPermalink = (userId: string) => `https://matrix.to/#/${userId}`;

const escapeRe = (s: string) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
/** Ponctuation qui aurait un sens en Markdown dans le texte d’un lien. */
const escapeMarkdown = (s: string) => s.replace(/[\\`*_[\]<>~|#!&]/g, "\\$&");

// Une mention est un mot entier : rien de collé avant (lettre, chiffre, @), ni après
// (lettre, chiffre, trait d’union : « @Marie » n’est pas dans « @Marie-Claire »).
const BEFORE = "(^|[^\\p{L}\\p{N}_@])";
const AFTER = "(?![\\p{L}\\p{N}_-])";
const ROOM = new RegExp(`${BEFORE}@room${AFTER}`, "iu");
/** Code en ligne et blocs de code : les mentions y restent du texte. */
const CODE = /(```[\s\S]*?(?:```|$)|`[^`\n]*`)/;

/**
 * Mention en cours de saisie : un « @ » en début de mot avant le curseur, et ce qui
 * le suit jusqu’au curseur. Un nom complet a des espaces (« @marie lef »), mais une
 * espace finale, un retour à la ligne, plus de trois mots ou une ponctuation
 * terminent la saisie : « @Marie Dupont ? » est une question, pas une recherche (#504).
 */
export function mentionQuery(text: string, cursor: number): { start: number; query: string } | null {
  const head = text.slice(0, cursor);
  const at = head.lastIndexOf("@");
  if (at < 0 || (at > 0 && /[\p{L}\p{N}_@]/u.test(head[at - 1]))) return null;
  const query = head.slice(at + 1);
  if (query.length > 60 || /\n|^\s|\s$/.test(query) || query.split(/\s+/).length > 3) return null;
  // Lettres, chiffres, espaces, et ce qu’un nom ou un identifiant contient (. _ - ’).
  if (/[^\p{L}\p{M}\p{N}\s._'’-]/u.test(query)) return null;
  return { start: at, query };
}

/** Mots d’un nom, sans accents ni majuscules : « Jean-Pierre Lefèvre » donne jean, pierre, lefevre. */
const words = (s: string) => fold(s).split(/[^\p{L}\p{N}]+/u).filter(Boolean);

/**
 * Chaque mot tapé commence un mot différent de la cible, dans n’importe quel ordre :
 * « mar lef » comme « lef mar » trouvent Marie Lefèvre. Rend le mot trouvé pour
 * chaque mot tapé, ou null.
 */
function assignWords(query: string[], target: string[]): number[] | null {
  const used = new Set<number>();
  const found: number[] = [];
  // Les plus longs d’abord : dans « m mar », « mar » prend Martin avant que « m » ne choisisse.
  const order = query.map((_, i) => i).sort((a, b) => query[b].length - query[a].length);
  for (const qi of order) {
    const wi = target.findIndex((word, i) => !used.has(i) && word.startsWith(query[qi]));
    if (wi < 0) return null;
    used.add(wi);
    found[qi] = wi;
  }
  return found;
}

/** La personne répond à ce qui est tapé : le début des mots de son nom ou de son identifiant. */
export function matchesPerson(query: string, name: string, userId: string): boolean {
  const q = words(query);
  return !q.length || !!assignWords(q, words(name)) || !!assignWords(q, words(nameFromId(userId)));
}

/**
 * Les personnes qui répondent au filtre « Filtrer les membres » (#1416). D’abord celles dont le nom,
 * sans l’organisation, contient le texte ou commence par ses mots. Puis celles que l’organisation ou
 * l’identifiant font trouver, au début d’un mot seulement : deux lettres prises au milieu du nom
 * d’un ministère gardaient presque toute la liste. L’ordre reçu est gardé dans chaque groupe.
 */
export function filterPeople<T extends { name: string; userId: string }>(people: T[], query: string): T[] {
  const text = fold(query.trim());
  if (!text) return people;
  const q = words(query);
  const byName: T[] = [];
  const byRest: T[] = [];
  for (const person of people) {
    const short = withoutOrganisation(person.name) || person.name;
    if (fold(short).includes(text) || (q.length && assignWords(q, words(short)))) byName.push(person);
    else if (
      // Un identifiant collé, serveur compris.
      (text.startsWith("@") && person.userId.toLowerCase().startsWith(text)) ||
      (q.length && matchesPerson(query, person.name, person.userId))
    )
      byRest.push(person);
  }
  return [...byName, ...byRest];
}

/** « @room » répond à room, aux mots de Mattermost (channel, all, here) et à « tout le canal ». */
const ROOM_WORDS = ["room", "channel", "all", "here", "tous", "tout", "canal"];

export function matchesRoom(query: string): boolean {
  const q = words(query);
  return !q.length || (q.length === 1 && ROOM_WORDS.some((w) => w.startsWith(q[0])));
}

/**
 * Parties du nom à mettre en gras : le début des mots tapés, en positions du nom
 * d’origine (une lettre accentuée compte pour une lettre).
 */
export function matchedRanges(name: string, query: string): Array<[number, number]> {
  const q = words(query);
  if (!q.length) return [];
  // Mots du nom, lettre à lettre : texte replié, et fin de chaque lettre dans le nom.
  const nameWords: Array<{ folded: string; ends: number[]; start: number }> = [];
  let current: (typeof nameWords)[number] | null = null;
  for (let i = 0; i < name.length; ) {
    const ch = String.fromCodePoint(name.codePointAt(i) ?? 0);
    const folded = fold(ch);
    const end = i + ch.length;
    if (/[\p{L}\p{N}]/u.test(folded || ch)) {
      if (!current) {
        current = { folded: "", ends: [], start: i };
        nameWords.push(current);
      }
      current.folded += folded;
      for (let k = 0; k < folded.length; k++) current.ends.push(end);
    } else if (!folded && current) {
      // Accent séparé de sa lettre : il la prolonge.
      current.ends[current.ends.length - 1] = end;
    } else {
      current = null;
    }
    i = end;
  }
  // Trouvé par l’identifiant seulement : rien en gras dans le nom.
  const found = assignWords(q, nameWords.map((word) => word.folded));
  if (!found) return [];
  return found
    .map((wi, qi): [number, number] => [nameWords[wi].start, nameWords[wi].ends[q[qi].length - 1]])
    .sort((a, b) => a[0] - b[0]);
}

/**
 * Message prêt à partir : le Markdown, où chaque mention choisie devient un lien
 * matrix.to, et les mentions de l’événement. Sans mention, `mentions` est nul et
 * le message part comme avant.
 */
export function withMentions(text: string, refs: MentionRef[]): { markdown: string; mentions: OutgoingMentions | null } {
  // Deux choix du même nom : le dernier l’emporte.
  const byLabel = new Map(refs.map((ref) => [ref.label, ref.userId]));
  const labels = [...byLabel.keys()].sort((a, b) => b.length - a.length).map(escapeRe);
  const re = labels.length ? new RegExp(`${BEFORE}(${labels.join("|")})${AFTER}`, "gu") : null;
  const userIds = new Set<string>();
  let room = false;
  const markdown = text
    .split(CODE)
    .map((part, index) => {
      if (index % 2) return part;
      if (ROOM.test(part)) room = true;
      if (!re) return part;
      return part.replace(re, (_match, lead: string, label: string) => {
        const userId = byLabel.get(label) ?? "";
        userIds.add(userId);
        return `${lead}[${escapeMarkdown(label.slice(1))}](<${userPermalink(userId)}>)`;
      });
    })
    .join("");
  if (!userIds.size && !room) return { markdown: text, mentions: null };
  return { markdown, mentions: { plain: text, userIds: [...userIds], room } };
}

/**
 * Mentions choisies dans le texte de la zone de saisie, en positions [début, fin[ : la
 * zone les montre comme des étiquettes (#552). Les mêmes que celles qui partent en lien
 * (`withMentions`) : un mot entier, hors du code.
 */
export function mentionRanges(text: string, refs: MentionRef[]): Array<[number, number]> {
  const labels = [...new Set(refs.map((ref) => ref.label))].sort((a, b) => b.length - a.length).map(escapeRe);
  if (!labels.length) return [];
  const re = new RegExp(`${BEFORE}(${labels.join("|")})${AFTER}`, "gu");
  const ranges: Array<[number, number]> = [];
  let at = 0;
  text.split(CODE).forEach((part, index) => {
    if (index % 2 === 0) {
      for (const match of part.matchAll(re)) {
        const start = at + (match.index ?? 0) + match[1].length;
        ranges.push([start, start + match[2].length]);
      }
    }
    at += part.length;
  });
  return ranges;
}

const escapeHtml = (s: string) =>
  s.replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c] ?? c);

/**
 * Brouillon en HTML, rangé avec son texte (#317) : chaque mention choisie y devient
 * un lien matrix.to, comme dans un message envoyé, et `editableMentions` la retrouve
 * à la reprise du brouillon. Null sans mention dans le texte.
 */
export function draftHtml(text: string, refs: MentionRef[]): string | null {
  const byLabel = new Map(refs.map((ref) => [ref.label, ref.userId]));
  if (!byLabel.size) return null;
  const labels = [...byLabel.keys()].sort((a, b) => b.length - a.length).map(escapeRe);
  const re = new RegExp(`${BEFORE}(${labels.join("|")})${AFTER}`, "gu");
  let html = "";
  let done = 0;
  for (const match of text.matchAll(re)) {
    const at = (match.index ?? 0) + match[1].length;
    const label = match[2];
    const href = escapeHtml(userPermalink(byLabel.get(label) ?? ""));
    html += `${escapeHtml(text.slice(done, at))}<a href="${href}">${escapeHtml(label)}</a>`;
    done = at + label.length;
  }
  return done ? html + escapeHtml(text.slice(done)) : null;
}

/**
 * Texte à modifier d’un message qui cite des personnes par des liens (envoyé par
 * Alpaga, Tchap ou Element) : chacune redevient « @Nom » dans le texte, et une
 * mention choisie, pour garder son lien à l’enregistrement.
 */
export function editableMentions(body: string, html: string | null): { text: string; refs: MentionRef[] } {
  if (!html || typeof DOMParser === "undefined") return { text: body, refs: [] };
  const doc = new DOMParser().parseFromString(html, "text/html");
  doc.querySelectorAll("mx-reply").forEach((reply) => reply.remove());
  const refs: MentionRef[] = [];
  let text = body;
  let from = 0;
  for (const link of doc.querySelectorAll("a[href]")) {
    const target = parsePermalink(link.getAttribute("href") ?? "");
    const name = (link.textContent ?? "").trim().replace(/^@/, "");
    if (target?.kind !== "user" || !name) continue;
    const label = `@${name}`;
    // « @Nom » (Alpaga) ou « Nom » seul (Element) : le premier après la mention précédente.
    let at = text.indexOf(label, from);
    if (at < 0) {
      at = text.indexOf(name, from);
      if (at < 0) continue;
      text = `${text.slice(0, at)}@${text.slice(at)}`;
    }
    from = at + label.length;
    refs.push({ label, userId: target.id });
  }
  return { text, refs };
}
