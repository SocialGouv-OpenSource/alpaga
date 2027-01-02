// Mise en forme des messages, sans jamais injecter de HTML : le HTML reçu
// (Tchap, Element…) comme le Markdown deviennent un arbre de balises d'une
// liste blanche, rendu ensuite en éléments React.

import {
  Component,
  createElement,
  Fragment,
  useEffect,
  useMemo,
  useState,
  type CSSProperties,
  type MouseEvent,
  type ReactNode,
} from "react";
import { openSheet } from "../mobile/nav";
import { IS_MOBILE } from "../mobile/platform";
import { IconCheck, IconCopy } from "../components/icons";
import { copyRich, copyText } from "./clipboard";
import { errorText, trimEndOf, withoutOrganisation } from "./format";
import type { CodeToken } from "./highlight";
import { openExternal, textShowsDestination } from "./links";
import { isPermalinkTo, parsePermalink, type Permalink } from "./permalinks";
import { avatarSrc, channelTitle, getState, notify, openPermalink, personName, useStore, type State } from "./store";
import { tableForClipboard } from "./tableCopy";

/** Nœud de l'arbre : du texte, ou une balise connue. */
export type RichNode = string | RichElement;

export interface RichElement {
  tag: string;
  attrs?: Record<string, string>;
  children: RichNode[];
}

const node = (tag: string, children: RichNode[] = [], attrs?: Record<string, string>): RichElement =>
  attrs ? { tag, children, attrs } : { tag, children };

/** Seuls ces liens s'ouvrent, dans le navigateur ou la messagerie du système. */
export const SAFE_URL = /^(?:https?:\/\/|mailto:)/i;

/**
 * Lien d'un message : une pastille pour une personne ou un salon Tchap (lien
 * de Tchap ou de matrix.to), qui s'ouvre dans Alpaga ; sinon un lien web.
 */
function linkTo(children: RichNode[], href: string): RichElement {
  const target = parsePermalink(href);
  return target ? node("mention", children, { kind: target.kind, id: target.id, href }) : node("a", children, { href });
}

// ------------------------------------------------------------ adresses web

const URL_ANYWHERE = /https?:\/\/[^\s<>"]+/gi;
const URL_HERE = /https?:\/\/[^\s<>"]+/iy;
const AUTOLINK_HERE = /<((?:https?:\/\/|mailto:)[^\s<>]+)>/iy;

const count = (text: string, ch: string) => text.split(ch).length - 1;

const TRAILING = /[.,;:!?'"»…]/;

/**
 * Retire d'une adresse la ponctuation finale et les parenthèses fermantes
 * orphelines. Une boucle plutôt qu'une expression `…+$` : son temps reste
 * proportionnel à la longueur, même pour une adresse piégée.
 */
function trimUrl(url: string): string {
  const open = count(url, "(");
  let close = count(url, ")");
  let end = url.length;
  for (;;) {
    while (end > 0 && TRAILING.test(url[end - 1])) end--;
    if (end > 0 && url[end - 1] === ")" && open < close) {
      end--;
      close--;
    } else return url.slice(0, end);
  }
}

/** Texte où les adresses web deviennent des liens. */
function linkify(text: string): RichNode[] {
  const out: RichNode[] = [];
  let last = 0;
  for (const match of text.matchAll(URL_ANYWHERE)) {
    const start = match.index ?? 0;
    if (start < last || (start > 0 && /[\w@/]/.test(text[start - 1]))) continue;
    const url = trimUrl(match[0]);
    if (start > last) out.push(text.slice(last, start));
    out.push(linkTo([url], url));
    last = start + url.length;
  }
  if (last < text.length) out.push(text.slice(last));
  return out;
}

// ------------------------------------------------------------ HTML reçu

/** Balises écartées avec tout leur contenu. */
const DROPPED = new Set([
  "script",
  "style",
  "head",
  "title",
  "iframe",
  "object",
  "embed",
  "svg",
  "math",
  "template",
  "noscript",
  "mx-reply",
  "textarea",
  "select",
  "button",
  "input",
  "form",
  "link",
  "meta",
  "base",
  "audio",
  "video",
  "canvas",
  "picture",
  "source",
  "map",
]);

/** Balises de la spécification Matrix gardées telles quelles ; les autres sont déballées. */
const KEPT = new Set([
  "p",
  "div",
  "br",
  "hr",
  "h1",
  "h2",
  "h3",
  "h4",
  "h5",
  "h6",
  "blockquote",
  "ul",
  "li",
  "b",
  "strong",
  "i",
  "em",
  "u",
  "s",
  "del",
  "sup",
  "sub",
  "code",
  "pre",
  "table",
  "thead",
  "tbody",
  "tfoot",
  "tr",
  "caption",
  "details",
  "summary",
]);

/** Conteneurs où les blancs entre balises ne sont pas du texte. */
const STRUCTURAL = new Set(["ul", "ol", "table", "thead", "tbody", "tfoot", "tr"]);

const COLOR = /^#[0-9a-f]{6}$/i;
const ALIGN = /^(?:left|center|right)$/;

/** HTML d'un message (format `org.matrix.custom.html`) → arbre de balises autorisées. */
export function parseHtml(html: string): RichNode[] {
  const doc = new DOMParser().parseFromString(html, "text/html");
  return walk(doc.body, false);
}

/** `raw` : dans un lien ou du code, le texte reste tel quel (blancs compris). */
function walk(parent: Element, raw: boolean): RichNode[] {
  const out: RichNode[] = [];
  const structural = STRUCTURAL.has(parent.tagName.toLowerCase());
  for (const child of Array.from(parent.childNodes)) {
    if (child.nodeType === Node.TEXT_NODE) {
      const text = child.textContent ?? "";
      if (!raw && !text.trim() && (structural || text.includes("\n"))) continue;
      if (raw) out.push(text);
      else out.push(...linkify(text));
    } else if (child.nodeType === Node.ELEMENT_NODE) {
      out.push(...element(child as Element, raw));
    }
  }
  return out;
}

function element(el: Element, raw: boolean): RichNode[] {
  const name = el.tagName.toLowerCase();
  if (DROPPED.has(name)) return [];
  const tag = name === "strike" ? "s" : name === "font" ? "span" : name;
  const children = walk(el, raw || tag === "a" || tag === "pre" || tag === "code");
  switch (tag) {
    case "a": {
      const href = el.getAttribute("href")?.trim() ?? "";
      return SAFE_URL.test(href) ? [linkTo(children, href)] : children;
    }
    case "img": {
      const src = el.getAttribute("src") ?? "";
      const alt = el.getAttribute("alt") ?? el.getAttribute("title") ?? "";
      if (!src.startsWith("mxc://")) return alt ? [alt] : [];
      const attrs: Record<string, string> = { src, alt };
      const height = Number(el.getAttribute("height"));
      if (height > 0) attrs.height = String(Math.min(height, 64));
      return [node("img", [], attrs)];
    }
    case "span": {
      const spoiler = el.getAttribute("data-mx-spoiler");
      if (spoiler !== null) return [node("spoiler", children, { reason: spoiler })];
      const attrs: Record<string, string> = {};
      const color = el.getAttribute("data-mx-color") ?? el.getAttribute("color");
      const bg = el.getAttribute("data-mx-bg-color");
      if (color && COLOR.test(color)) attrs.color = color;
      if (bg && COLOR.test(bg)) attrs.bg = bg;
      return Object.keys(attrs).length ? [node("span", children, attrs)] : children;
    }
    case "code": {
      // Langue d'un bloc, comme Element l'écrit : <pre><code class="language-bash"> (#788).
      const lang = /(?:^|\s)language-([\w+#.-]{1,20})(?:\s|$)/.exec(el.getAttribute("class") ?? "")?.[1];
      return [node("code", children, lang ? { lang } : undefined)];
    }
    case "ol": {
      const start = el.getAttribute("start") ?? "";
      return [node("ol", children, /^\d{1,9}$/.test(start) && Number(start) !== 1 ? { start } : undefined)];
    }
    case "li":
      return [raw ? node("li", children) : taskItem(children)];
    case "th":
    case "td": {
      const align = (el.getAttribute("align") ?? (el as HTMLElement).style?.textAlign ?? "").toLowerCase();
      return [node(tag, children, ALIGN.test(align) ? { align } : undefined)];
    }
    default:
      return KEPT.has(tag) ? [node(tag, children)] : children;
  }
}

// ------------------------------------------------------------ listes de tâches

const TASK = /^\s*\[([ xX])\]\s+/;

/** Élément de liste : « [ ] » ou « [x] » en tête, suivi d'un texte, y devient une case (#2012). */
function taskItem(children: RichNode[]): RichElement {
  const at = children.findIndex((n) => typeof n !== "string" || n.trim());
  const first = children[at];
  // Liste aérée : la case va dans le premier paragraphe, sur la ligne du texte.
  const inside = typeof first === "object" && first.tag === "p" ? first.children : null;
  const line = inside ?? children.slice(Math.max(at, 0));
  const found = typeof line[0] === "string" ? TASK.exec(line[0]) : null;
  const rest = found ? (line[0] as string).slice(found[0].length) : "";
  if (!found || (!rest && line.length === 1)) return node("li", children);
  const task = [node("task", [], { done: found[1] === " " ? "" : "1" }), ...(rest ? [rest] : []), ...line.slice(1)];
  return node("li", inside ? [node("p", task), ...children.slice(at + 1)] : task, { task: "1" });
}

// ------------------------------------------------------------ Markdown : blocs

// Ces expressions lisent des lignes reçues. Chacune n'a qu'une façon de découper une ligne, pour
// que son temps de calcul reste proportionnel à la longueur (#1336) : deux répétitions voisines ne
// se disputent jamais les mêmes caractères.
export const FENCE = /^( {0,3})(`{3,}(?!`)|~{3,}(?!~))(?=[^`]*$)[ \t]*([^\s`]*)/;
export const ATX = /^ {0,3}(#{1,6})(?:[ \t](.*))?$/;
const RULE = /^ {0,3}(?:(?:\*[ \t]*){3,}|(?:-[ \t]*){3,}|(?:_[ \t]*){3,})$/;
const QUOTE = /^ {0,3}> ?/;
export const ITEM = /^( {0,3})([-+*]|\d{1,9}[.)])(?:([ \t]+)(?![ \t])(.*))?$/;
const SETEXT = /^ {0,3}(?:=+|-+)[ \t]*$/;
export const DELIMITER_ROW = /^ {0,3}\|?[ \t]*:?-+:?[ \t]*(?:\|[ \t]*:?-+:?[ \t]*)*(?:\|[ \t]*)?$/;
const INDENTED = /^ {4}/;

/**
 * Limites contre les messages piégés. Au-delà de `MAX_MARKDOWN` caractères,
 * le texte reste brut, avec ses liens : certaines formes de Markdown coûtent
 * un temps qui croît comme le carré de la longueur. Au-delà de `MAX_DEPTH`
 * niveaux, citations et listes ne s'imbriquent plus : chaque niveau est un
 * appel de fonction, et des milliers de « > » feraient déborder la pile.
 */
export const MAX_MARKDOWN = 10_000;
const MAX_DEPTH = 16;

/**
 * Texte d'un message lu comme du Markdown, comme le font Element et Tchap :
 * titres, listes (imbriquées, numérotées), citations, blocs de code, tableaux,
 * séparateurs ; un retour à la ligne reste un retour à la ligne.
 */
export function parseMarkdown(text: string): RichNode[] {
  const normalized = text.replace(/\r\n?/g, "\n");
  if (normalized.length > MAX_MARKDOWN) return unformatted(normalized);
  const lines = normalized
    .split("\n")
    .map((line) => line.replace(/^[ \t]+/, (lead) => lead.replace(/\t/g, "    ")));
  return blocks(lines, 0);
}

/** Texte brut : seulement les retours à la ligne et les adresses web. */
function unformatted(text: string): RichNode[] {
  return [node("p", linkedLines(text))];
}

function linkedLines(text: string): RichNode[] {
  const out: RichNode[] = [];
  text.split("\n").forEach((line, index) => {
    if (index) out.push(node("br"));
    out.push(...linkify(line));
  });
  return out;
}

/** Texte d'un titre : sans les blancs autour, ni les « # » de fermeture qu'un blanc précède. */
export function headingText(rest: string): string {
  const text = trimEndOf(rest.replace(/^[ \t]+/, ""), /[ \t]/);
  const open = trimEndOf(text, /#/);
  return open.length < text.length && /[ \t]$/.test(open) ? trimEndOf(open, /[ \t]/) : text;
}

const leading = (line: string) => line.length - line.trimStart().length;
const unindent = (line: string, n: number) => line.replace(new RegExp(`^ {0,${n}}`), "");

/** Ligne qui coupe un paragraphe (une liste numérotée seulement si elle commence à 1). */
function interrupts(line: string): boolean {
  if (FENCE.test(line) || ATX.test(line) || RULE.test(line) || QUOTE.test(line)) return true;
  const item = ITEM.exec(line);
  if (!item || !item[4]?.trim()) return false;
  return !/^\d/.test(item[2]) || parseInt(item[2], 10) === 1;
}

function blocks(lines: string[], depth: number): RichNode[] {
  // Trop profond : la suite reste du texte (voir MAX_DEPTH).
  if (depth >= MAX_DEPTH) return [node("p", inline(lines.join("\n")))];
  const out: RichNode[] = [];
  let i = 0;
  while (i < lines.length) {
    const line = lines[i];
    if (!line.trim()) {
      i++;
      continue;
    }
    const fence = FENCE.exec(line);
    if (fence) {
      const [, indent, marker, lang] = fence;
      const closing = new RegExp(`^ {0,3}${marker[0]}{${marker.length},}[ \\t]*$`);
      const code: string[] = [];
      i++;
      while (i < lines.length && !closing.test(lines[i])) code.push(unindent(lines[i++], indent.length));
      i++;
      out.push(node("pre", [node("code", [code.join("\n")], lang ? { lang } : undefined)]));
      continue;
    }
    const heading = ATX.exec(line);
    if (heading) {
      out.push(node(`h${heading[1].length}`, inline(headingText(heading[2] ?? ""))));
      i++;
      continue;
    }
    if (RULE.test(line)) {
      out.push(node("hr"));
      i++;
      continue;
    }
    if (QUOTE.test(line)) {
      const inner: string[] = [];
      while (i < lines.length && QUOTE.test(lines[i])) inner.push(lines[i++].replace(QUOTE, ""));
      out.push(node("blockquote", blocks(inner, depth + 1)));
      continue;
    }
    if (ITEM.test(line)) {
      const [list, next] = listAt(lines, i, depth);
      out.push(list);
      i = next;
      continue;
    }
    if (isTableStart(lines, i)) {
      const [table, next] = tableAt(lines, i);
      out.push(table);
      i = next;
      continue;
    }
    if (INDENTED.test(line)) {
      const code: string[] = [];
      while (i < lines.length && (INDENTED.test(lines[i]) || !lines[i].trim())) code.push(lines[i++].slice(4));
      while (code.length && !code[code.length - 1].trim()) code.pop();
      out.push(node("pre", [node("code", [code.join("\n")])]));
      continue;
    }
    // Paragraphe, ou titre souligné (=== ou ---).
    const para: string[] = [];
    let level = 0;
    while (i < lines.length && lines[i].trim()) {
      if (para.length && SETEXT.test(lines[i])) {
        level = lines[i].trim().startsWith("=") ? 1 : 2;
        i++;
        break;
      }
      if (para.length && (interrupts(lines[i]) || isTableStart(lines, i))) break;
      para.push(lines[i].trim());
      i++;
    }
    out.push(node(level ? `h${level}` : "p", inline(para.join("\n"))));
  }
  return out;
}

/** Liste à puces ou numérotée ; les éléments plus indentés y sont imbriqués. */
function listAt(lines: string[], start: number, depth: number): [RichElement, number] {
  const marker = ITEM.exec(lines[start])?.[2] ?? "-";
  const ordered = /^\d/.test(marker);
  const kind = ordered ? marker.slice(-1) : marker;
  const sameList = (line: string) => {
    const m = ITEM.exec(line);
    if (!m || RULE.test(line)) return null;
    return (ordered ? /^\d/.test(m[2]) && m[2].endsWith(kind) : m[2] === kind) ? m : null;
  };
  const items: { content: RichNode[]; task: boolean }[] = [];
  let loose = false;
  let i = start;
  for (let item = sameList(lines[i]); item; item = i < lines.length ? sameList(lines[i]) : null) {
    const width = item[1].length + item[2].length + (item[3] ? Math.min(item[3].length, 4) : 1);
    const body = [item[4] ?? ""];
    i++;
    while (i < lines.length) {
      const line = lines[i];
      if (!line.trim()) {
        let j = i;
        while (j < lines.length && !lines[j].trim()) j++;
        if (j < lines.length && leading(lines[j]) >= width) {
          for (; i < j; i++) body.push("");
          loose = true;
          continue;
        }
        if (j < lines.length && sameList(lines[j])) loose = true;
        i = j;
        break;
      }
      if (leading(line) >= width) {
        body.push(line.slice(width));
        i++;
        continue;
      }
      if (ITEM.test(line) || interrupts(line)) break;
      body.push(line.trim()); // suite du paragraphe, sans retrait
      i++;
    }
    // Lu dans la source : « \[x] », échappé, reste du texte.
    items.push({ content: blocks(body, depth + 1), task: /^\[[ xX]\][ \t]+\S/.test(body[0]) });
  }
  // Liste serrée : le texte des éléments n'est pas mis en paragraphes.
  const children = items.map(({ content, task }) => {
    const inner = loose ? content : content.flatMap((b) => (typeof b !== "string" && b.tag === "p" ? b.children : [b]));
    return task ? taskItem(inner) : node("li", inner);
  });
  const startAt = ordered ? parseInt(marker, 10) : 1;
  return [node(ordered ? "ol" : "ul", children, startAt !== 1 ? { start: String(startAt) } : undefined), i];
}

/** Cellules d'une ligne de tableau (barres échappées « \| » comprises). */
function cells(line: string): string[] {
  let row = line.trim();
  if (row.startsWith("|")) row = row.slice(1);
  if (row.endsWith("|") && !row.endsWith("\\|")) row = row.slice(0, -1);
  // Sans assertion arrière, que les moteurs anciens refusent (#1243) : une barre échappée est
  // recollée à la cellule qu'elle coupait.
  const out: string[] = [];
  let escaped = false;
  for (const part of row.split("|")) {
    if (escaped) out[out.length - 1] += `|${part}`;
    else out.push(part);
    escaped = part.endsWith("\\");
  }
  return out.map((cell) => cell.trim().replace(/\\\|/g, "|"));
}

function isTableStart(lines: string[], i: number): boolean {
  const next = lines[i + 1];
  if (!lines[i].includes("|") || next === undefined || !next.includes("|") || !DELIMITER_ROW.test(next)) return false;
  return cells(lines[i]).length === cells(next).length;
}

function tableAt(lines: string[], start: number): [RichElement, number] {
  const header = cells(lines[start]);
  const aligns = cells(lines[start + 1]).map((d) =>
    d.startsWith(":") && d.endsWith(":") ? "center" : d.endsWith(":") ? "right" : d.startsWith(":") ? "left" : "",
  );
  const row = (values: string[], tag: "th" | "td") =>
    node(
      "tr",
      header.map((_, c) => node(tag, inline(values[c] ?? ""), aligns[c] ? { align: aligns[c] } : undefined)),
    );
  const body: RichElement[] = [];
  let i = start + 2;
  while (i < lines.length && lines[i].trim() && !interrupts(lines[i])) body.push(row(cells(lines[i++]), "td"));
  const parts = [node("thead", [row(header, "th")])];
  if (body.length) parts.push(node("tbody", body));
  return [node("table", parts), i];
}

// ------------------------------------------------------------ Markdown : texte

const ESCAPABLE = /^[!"#$%&'()*+,\-./:;<=>?@[\\\]^_`{|}~]$/;
const SPACE = /\s/;
const PUNCT = /[\p{P}\p{S}]/u;
const WORD = /[\p{L}\p{N}]/u;

/** Longueur de la suite de caractères identiques qui commence en `i`. */
function runAt(text: string, i: number): number {
  let j = i;
  while (j < text.length && text[j] === text[i]) j++;
  return j - i;
}

/** Fin d'un code en ligne : la prochaine suite d'accents graves de même longueur. */
function codeClose(text: string, from: number, run: number): number {
  let j = from;
  while (j < text.length) {
    if (text[j] !== "`") {
      j++;
      continue;
    }
    const r = runAt(text, j);
    if (r === run) return j;
    j += r;
  }
  return -1;
}

/** `*`, `_` ou `~` qui peut ouvrir une mise en forme (règles de CommonMark). */
function opens(text: string, i: number, run: number): boolean {
  const before = i > 0 ? text[i - 1] : " ";
  const after = i + run < text.length ? text[i + run] : " ";
  if (SPACE.test(after)) return false;
  const left = !PUNCT.test(after) || SPACE.test(before) || PUNCT.test(before);
  return left && (text[i] !== "_" || !WORD.test(before));
}

function closes(text: string, j: number, run: number): boolean {
  const before = j > 0 ? text[j - 1] : " ";
  const after = j + run < text.length ? text[j + run] : " ";
  if (SPACE.test(before)) return false;
  const right = !PUNCT.test(before) || SPACE.test(after) || PUNCT.test(after);
  return right && (text[j] !== "_" || !WORD.test(after));
}

/** Position du délimiteur fermant (`n` fois `c`), en sautant le code et les échappements. */
function closeAt(text: string, from: number, c: string, n: number): number {
  let j = from;
  while (j < text.length) {
    const ch = text[j];
    if (ch === "\\") {
      j += 2;
      continue;
    }
    if (ch === "`") {
      const r = runAt(text, j);
      const end = codeClose(text, j + r, r);
      j = end < 0 ? j + r : end + r;
      continue;
    }
    if (ch !== c) {
      j++;
      continue;
    }
    const r = runAt(text, j);
    if (r === n && j > from && closes(text, j, r)) return j;
    j += r;
  }
  return -1;
}

/** Gras, italique, gras italique ou barré qui commence en `i`. */
function emphasisAt(
  text: string,
  i: number,
  run: number,
  inLink: boolean,
): { literal: string; span: RichElement; end: number } | null {
  const c = text[i];
  const open = i + run;
  if (!opens(text, i, run)) return null;
  if (c === "~") {
    if (run !== 2) return null;
    const close = closeAt(text, open, "~", 2);
    return close < 0 ? null : { literal: "", span: node("del", inline(text.slice(open, close), inLink)), end: close + 2 };
  }
  for (let n = Math.min(run, 3); n >= 1; n--) {
    const close = closeAt(text, open, c, n);
    if (close < 0) continue;
    const content = inline(text.slice(open, close), inLink);
    const span = n === 3 ? node("strong", [node("em", content)]) : node(n === 2 ? "strong" : "em", content);
    return { literal: text.slice(i, i + run - n), span, end: close + n };
  }
  return null;
}

/**
 * Ce que contiennent les parenthèses d'un lien : une adresse, et un titre facultatif. Un titre
 * seul, avec des blancs devant, est un lien sans adresse.
 */
const TARGET =
  /^(?:\s*(?!\s)(?:<([^<>\n]*)>|(\S*))(?:\s+(?:"[^"]*"|'[^']*'|\([^)]*\)))?|\s+(?:"[^"]*"|'[^']*'|\([^)]*\)))\s*$/;

/** Adresse lue entre les parenthèses d'un lien ; `null` si ce n'en est pas une. */
export function linkTarget(inside: string): string | null {
  const target = TARGET.exec(inside);
  return target && (target[1] ?? target[2] ?? "");
}

/** Code en ligne, sans l'espace qui l'entoure des deux côtés ; un code fait de blancs reste entier. */
export function codeText(code: string): string {
  const padded = code.startsWith(" ") && code.endsWith(" ") && /\S/.test(code) && !/[\n\r\u2028\u2029]/.test(code);
  return padded ? code.slice(1, -1) : code;
}

/** `[texte](adresse "titre")` qui commence en `i` (sur le crochet ouvrant). */
function linkAt(text: string, i: number): { label: string; href: string; end: number } | null {
  let depth = 0;
  let j = i;
  for (; j < text.length; j++) {
    const ch = text[j];
    if (ch === "\\") j++;
    else if (ch === "[") depth++;
    else if (ch === "]" && --depth === 0) break;
  }
  if (j >= text.length || text[j + 1] !== "(") return null;
  let k = j + 2;
  let parens = 1;
  for (; k < text.length; k++) {
    const ch = text[k];
    if (ch === "\\") k++;
    else if (ch === "\n") return null;
    else if (ch === "(") parens++;
    else if (ch === ")" && --parens === 0) break;
  }
  if (k >= text.length) return null;
  const href = linkTarget(text.slice(j + 2, k));
  return href === null ? null : { label: text.slice(i + 1, j), href, end: k + 1 };
}

/** Mise en forme dans une ligne : code, liens, gras, italique, barré, adresses web. */
function inline(text: string, inLink = false): RichNode[] {
  const out: RichNode[] = [];
  let buffer = "";
  const push = (...nodes: RichNode[]) => {
    if (buffer) out.push(buffer);
    buffer = "";
    out.push(...nodes);
  };
  let i = 0;
  while (i < text.length) {
    const c = text[i];
    if (c === "\\" && i + 1 < text.length) {
      if (text[i + 1] === "\n") {
        push(node("br"));
        i += 2;
        continue;
      }
      if (ESCAPABLE.test(text[i + 1])) {
        buffer += text[i + 1];
        i += 2;
        continue;
      }
    }
    if (c === "\n") {
      push(node("br"));
      i++;
      continue;
    }
    if (c === "`") {
      const run = runAt(text, i);
      const close = codeClose(text, i + run, run);
      if (close < 0) {
        buffer += text.slice(i, i + run);
        i += run;
        continue;
      }
      push(node("code", [codeText(text.slice(i + run, close).replace(/\n/g, " "))]));
      i = close + run;
      continue;
    }
    if (!inLink && c === "<") {
      AUTOLINK_HERE.lastIndex = i;
      const auto = AUTOLINK_HERE.exec(text);
      if (auto) {
        push(linkTo([auto[1].replace(/^mailto:/i, "")], auto[1]));
        i += auto[0].length;
        continue;
      }
    }
    if (!inLink && (c === "h" || c === "H") && (i === 0 || !/[\w@/]/.test(text[i - 1]))) {
      URL_HERE.lastIndex = i;
      const bare = URL_HERE.exec(text);
      if (bare) {
        const url = trimUrl(bare[0]);
        push(linkTo([url], url));
        i += url.length;
        continue;
      }
    }
    if (!inLink && (c === "[" || (c === "!" && text[i + 1] === "["))) {
      const image = c === "!";
      const link = linkAt(text, image ? i + 1 : i);
      if (link) {
        // Une image extérieure n'est jamais chargée : elle devient un lien.
        const label = image ? [link.label || link.href] : inline(link.label, true);
        if (SAFE_URL.test(link.href)) push(linkTo(label.length ? label : [link.href], link.href));
        else push(...label);
        i = link.end;
        continue;
      }
    }
    if (c === "*" || c === "_" || c === "~") {
      const run = runAt(text, i);
      const found = emphasisAt(text, i, run, inLink);
      if (found) {
        buffer += found.literal;
        push(found.span);
        i = found.end;
        continue;
      }
      buffer += text.slice(i, i + run);
      i += run;
      continue;
    }
    buffer += c;
    i++;
  }
  if (buffer) out.push(buffer);
  return out;
}

// ------------------------------------------------------------ rendu

/** Balises rendues telles quelles ; les autres ont leur cas plus bas. */
const PLAIN = new Set([
  "p",
  "div",
  "h1",
  "h2",
  "h3",
  "h4",
  "h5",
  "h6",
  "blockquote",
  "ul",
  "b",
  "strong",
  "i",
  "em",
  "u",
  "s",
  "del",
  "sup",
  "sub",
  "pre",
  "thead",
  "tbody",
  "tfoot",
  "tr",
  "caption",
  "details",
  "summary",
]);

function onLinkClick(event: MouseEvent<HTMLAnchorElement>) {
  event.preventDefault();
  const href = event.currentTarget.getAttribute("href") ?? "";
  const text = event.currentTarget.textContent ?? "";
  // Au doigt, pas de survol pour lire l'adresse : un lien dont le texte ne montre pas le
  // site où il mène passe par une feuille qui le montre, avant de s'ouvrir (#245).
  if (IS_MOBILE && !textShowsDestination(text, href)) openSheet({ kind: "link", href, text });
  else openExternal(href);
}

function colors(attrs: Record<string, string>): CSSProperties | undefined {
  return attrs.color || attrs.bg ? { color: attrs.color, backgroundColor: attrs.bg } : undefined;
}

/** Ce qu'Alpaga sait d'une personne ou d'un canal cité ; `null` : canal dont on n'est pas membre. */
function pillName(s: State, kind: "room" | "user", id: string): string | null {
  if (kind === "user") return personName(s, id);
  const known = [...s.channels, ...s.replaced].find((c) => isPermalinkTo(c, { kind, id }));
  return known ? channelTitle(known) : null;
}

/**
 * Personne ou canal Tchap cité : un clic ouvre la conversation dans Alpaga
 * (un canal dont on n'est pas membre s'ouvre dans Tchap, dans le navigateur).
 *
 * La pastille montre ce qu'Alpaga sait de sa cible, jamais le texte du lien,
 * comme dans Element : sinon n'importe qui pourrait afficher « Directeur
 * général » en pointant sur son propre compte.
 */
function Pill({
  kind,
  id,
  href,
  bare,
  children,
}: {
  kind: "room" | "user";
  id: string;
  href: string;
  bare: boolean;
  children: ReactNode;
}) {
  const label = useStore((s) => pillName(s, kind, id));
  const open = (event: MouseEvent<HTMLAnchorElement>) => {
    event.preventDefault();
    openPermalink(parsePermalink(href) ?? { kind, id }, href);
  };
  // Canal dont on n'est pas membre, sous un texte de l'auteur : un lien
  // ordinaire (ce texte, et l'adresse au survol), pas une pastille.
  if (label === null && !bare) {
    return (
      <a href={href} title={href} rel="noreferrer noopener" onClick={open}>
        {children}
      </a>
    );
  }
  const shown = label ?? "Conversation Tchap";
  return (
    <a
      className={`pill${kind === "room" ? " room" : ""}`}
      href={href}
      title={kind === "user" ? `Écrire à ${shown}\n${id}` : `Ouvrir ${shown}`}
      onClick={open}
    >
      {shown}
    </a>
  );
}

/** Texte masqué (« divulgâcheur ») : affiché au clic. */
function Spoiler({ reason, children }: { reason?: string; children: ReactNode }) {
  const [shown, setShown] = useState(false);
  if (shown) return <span className="spoiler shown">{children}</span>;
  const label = reason ? `Texte masqué (${reason}) : cliquer pour l’afficher` : "Texte masqué : cliquer pour l’afficher";
  return (
    <span
      className="spoiler"
      role="button"
      tabIndex={0}
      title={label}
      aria-label={label}
      onClick={() => setShown(true)}
      onKeyDown={(e) => {
        if (e.key === "Enter" || e.key === " ") {
          e.preventDefault();
          setShown(true);
        }
      }}
    >
      {reason && <span className="spoiler-reason">{reason}</span>}
      <span className="spoiler-text">{children}</span>
    </span>
  );
}

/**
 * Coloration d'un bloc qui annonce son langage (#969). Le coloriseur est chargé à part, au
 * premier bloc qui en a besoin ; en attendant, et pour un langage qu'il ne connaît pas, le
 * bloc s'affiche tel quel.
 */
function useHighlight(lang: string | undefined, text: string): CodeToken[] | null {
  const [tokens, setTokens] = useState<CodeToken[] | null>(null);
  useEffect(() => {
    setTokens(null);
    if (!lang) return;
    let live = true;
    let cancel = () => {};
    import("./highlight").then(
      (module) => {
        // Un bloc à la fois, pour ne pas figer la page (voir `highlightLater`).
        if (live) cancel = module.highlightLater(text, lang, (found) => live && setTokens(found));
      },
      () => {},
    );
    return () => {
      live = false;
      cancel();
    };
  }, [lang, text]);
  return tokens;
}

/** « Copier », dans le coin d'un bloc de code ou d'un tableau ; « Copié » deux secondes, avec une annonce. */
function CopyTool({ label, title, done, copy }: { label: string; title: string; done: string; copy: () => Promise<void> }) {
  const [copied, setCopied] = useState(false);
  useEffect(() => {
    if (!copied) return;
    const timer = setTimeout(() => setCopied(false), 2000);
    return () => clearTimeout(timer);
  }, [copied]);
  const run = () =>
    copy().then(
      () => {
        setCopied(true);
        notify(done);
      },
      (e: unknown) => notify(errorText(e)),
    );
  return (
    <button type="button" className="md-copy" aria-label={label} title={title} onClick={() => void run()}>
      {copied ? <IconCheck size={14} /> : <IconCopy size={14} />}
      <span aria-hidden="true">{copied ? "Copié" : "Copier"}</span>
    </button>
  );
}

/**
 * Bloc de code (#788) : sa langue, s'il en a une, et « Copier », comme dans Mattermost et
 * Element. Le bouton se montre au survol et au focus ; toujours au doigt. Une annonce dit
 * « Code copié. ».
 */
function CodeBlock({ lang, text, children }: { lang?: string; text: string; children: ReactNode }) {
  const tokens = useHighlight(lang, text);
  return (
    <div className="md-code">
      <pre>
        {tokens ? (
          <code>
            {tokens.map((token, i) =>
              token.kind ? (
                <span key={i} className={token.kind}>
                  {token.text}
                </span>
              ) : (
                token.text
              ),
            )}
          </code>
        ) : (
          children
        )}
      </pre>
      <div className="md-tools">
        {lang && <span className="md-code-lang">{lang}</span>}
        <CopyTool
          label={lang ? `Copier le code ${lang}` : "Copier le code"}
          title="Copier le code"
          done="Code copié."
          copy={() => copyText(text)}
        />
      </div>
    </div>
  );
}

/** Tableau (#2011) : « Copier », comme pour le code, le rend prêt à coller dans un tableur. */
function TableBlock({ nodes, children }: { nodes: RichNode[]; children: ReactNode }) {
  const copy = () => {
    const { html, text } = tableForClipboard(nodes, ({ attrs }) =>
      pillName(getState(), attrs?.kind === "room" ? "room" : "user", attrs?.id ?? ""),
    );
    // Sans le HTML, le texte à tabulations suffit à un tableur.
    return copyRich(html, text, null).catch(() => copyText(text));
  };
  return (
    <div className="md-table-block">
      <div className="md-table">
        <table>{children}</table>
      </div>
      <div className="md-tools">
        <CopyTool label="Copier le tableau" title="Copier le tableau" done="Tableau copié." copy={copy} />
      </div>
    </div>
  );
}

// ------------------------------------------------------------ mentions écrites sans lien

const escapeRe = (s: string) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

/**
 * Mentions écrites sans lien qui vous concernent, comme dans Mattermost :
 * « @room » (tout le canal), « @ » suivi de votre nom ou de votre prénom, et
 * votre nom complet. Pas le prénom seul : trop courant dans les phrases.
 */
function mentionMatcher(name: string): RegExp {
  const parts = ["@room"];
  // Sans le « [Organisation] » que Tchap ajoute au nom affiché.
  const full = withoutOrganisation(name);
  if (full) {
    parts.push(`@${escapeRe(full)}`, `@${escapeRe(full.split(/\s+/)[0])}`);
    if (/\s/.test(full)) parts.push(escapeRe(full));
  }
  // Mot entier : ni lettre, ni chiffre, ni @ ni trait d'union juste avant ; ni lettre, ni chiffre,
  // ni trait d'union juste après (« @Marie » ne prend pas « @Marie-Claire »).
  return new RegExp(`(^|[^\\p{L}\\p{N}_@-])(${parts.join("|")})(?![\\p{L}\\p{N}_-])`, "giu");
}

function markMentions(text: string, re: RegExp, key: string): ReactNode {
  const out: ReactNode[] = [];
  let last = 0;
  re.lastIndex = 0;
  for (let m = re.exec(text); m; m = re.exec(text)) {
    const start = m.index + m[1].length;
    if (start > last) out.push(text.slice(last, start));
    const room = m[2].toLowerCase() === "@room";
    out.push(
      <span
        key={`${key}~${start}`}
        className={`pill ${room ? "everyone" : "me"}`}
        title={room ? "Mention de tout le canal" : "Mention de votre nom"}
      >
        {m[2]}
      </span>,
    );
    last = start + m[2].length;
  }
  if (!out.length) return text;
  if (last < text.length) out.push(text.slice(last));
  return <Fragment key={key}>{out}</Fragment>;
}

function render(nodes: RichNode[], key: string, hl: RegExp | null = null): ReactNode[] {
  return nodes.map((n, index) => {
    const k = `${key}.${index}`;
    if (typeof n === "string") return hl ? markMentions(n, hl, k) : n;
    const a = n.attrs ?? {};
    // Ni dans un lien ni dans du code : la mention y reste du texte.
    const plain = n.tag === "a" || n.tag === "mention" || n.tag === "code" || n.tag === "pre";
    const inner = () => render(n.children, k, plain ? null : hl);
    switch (n.tag) {
      case "br":
        return <br key={k} />;
      case "hr":
        return <hr key={k} />;
      case "img": {
        const src = avatarSrc(a.src);
        if (!src) return a.alt || null;
        return (
          <img
            key={k}
            className="md-emote"
            src={src}
            alt={a.alt}
            title={a.alt || undefined}
            style={a.height ? { height: Number(a.height) } : undefined}
          />
        );
      }
      case "a":
        return (
          <a key={k} href={a.href} title={a.href} rel="noreferrer noopener" onClick={onLinkClick}>
            {inner()}
          </a>
        );
      case "mention": {
        // Lien collé tel quel : la pastille montre le nom plutôt que l'adresse.
        const bare = n.children.length === 1 && n.children[0] === a.href;
        return (
          <Pill key={k} kind={a.kind === "room" ? "room" : "user"} id={a.id} href={a.href} bare={bare}>
            {inner()}
          </Pill>
        );
      }
      case "spoiler":
        return (
          <Spoiler key={k} reason={a.reason}>
            {inner()}
          </Spoiler>
        );
      case "span":
        return (
          <span key={k} style={colors(a)}>
            {inner()}
          </span>
        );
      case "code":
        return <code key={k}>{inner()}</code>;
      case "pre": {
        const code = n.children.length === 1 && typeof n.children[0] !== "string" ? n.children[0] : null;
        const lang = code?.tag === "code" ? code.attrs?.lang : undefined;
        return (
          <CodeBlock key={k} lang={lang} text={plainText(n.children)}>
            {inner()}
          </CodeBlock>
        );
      }
      case "ol":
        return (
          <ol key={k} start={a.start ? Number(a.start) : undefined}>
            {inner()}
          </ol>
        );
      case "li":
        return (
          <li key={k} className={a.task ? "md-task" : undefined}>
            {inner()}
          </li>
        );
      case "task":
        // Un état, pas une commande : la case ne se coche pas, l'auteur modifie son message.
        return (
          <span key={k} className="md-task-box" role="img" aria-label={a.done ? "Fait" : "À faire"} title={a.done ? "Fait" : "À faire"}>
            {/* Invisible : une liste sélectionnée à la main garde l'état de ses tâches. */}
            <span className="md-task-mark">{a.done ? "[x] " : "[ ] "}</span>
            {a.done && <IconCheck size={12} />}
          </span>
        );
      case "table":
        return (
          <TableBlock key={k} nodes={n.children}>
            {inner()}
          </TableBlock>
        );
      case "th":
      case "td":
        return createElement(
          n.tag,
          { key: k, style: a.align ? { textAlign: a.align as CSSProperties["textAlign"] } : undefined },
          inner(),
        );
      default:
        return PLAIN.has(n.tag) ? createElement(n.tag, { key: k }, inner()) : <Fragment key={k}>{inner()}</Fragment>;
    }
  });
}

// ------------------------------------------------------------ liens d'un message

export interface MessageLink {
  href: string;
  /** Texte du lien, s'il dit autre chose que l'adresse. */
  label: string | null;
}

/** Le message visé par un lien : son canal (identifiant ou adresse) et son identifiant. */
export type MessageTarget = Permalink & { eventId: string };

/** Texte qui n'est qu'une adresse (avec ou sans `https://`). */
const LOOKS_LIKE_URL = /^(?:https?:\/\/)?[\w-]+(?:\.[\w-]+)+(?:[/?#]\S*)?$/i;

function plainText(nodes: RichNode[]): string {
  return nodes.map((n) => (typeof n === "string" ? n : plainText(n.children))).join("");
}

/** Liens web d'un arbre, dans l'ordre et sans doublon ; ceux d'un texte masqué restent cachés. */
function collectLinks(nodes: RichNode[], out: MessageLink[] = []): MessageLink[] {
  for (const n of nodes) {
    if (typeof n === "string" || n.tag === "spoiler") continue;
    const href = n.tag === "a" ? n.attrs?.href : undefined;
    if (href && /^https?:\/\//i.test(href)) {
      const text = plainText(n.children).trim();
      if (!out.some((l) => l.href === href)) out.push({ href, label: text && !LOOKS_LIKE_URL.test(text) ? text : null });
    } else {
      collectLinks(n.children, out);
    }
  }
  return out;
}

/** Messages visés par les liens d'un arbre (#1814), sans doublon ; ceux d'un texte masqué restent cachés. */
function collectTargets(nodes: RichNode[], out: MessageTarget[] = []): MessageTarget[] {
  for (const n of nodes) {
    if (typeof n === "string" || n.tag === "spoiler") continue;
    const target = n.tag === "mention" ? parsePermalink(n.attrs?.href ?? "") : null;
    if (target?.eventId) {
      if (!out.some((t) => t.id === target.id && t.eventId === target.eventId)) out.push({ ...target, eventId: target.eventId });
    } else collectTargets(n.children, out);
  }
  return out;
}

/** Messages visés par les liens d'un message. */
export const messageTargets = (body: string, html?: string | null): MessageTarget[] => collectTargets(parseBody(body, html));

/** Liens web d'un message (adresse et intitulé), pour ses cartes et les signets d'un canal. */
export function messageLinks(body: string, html?: string | null): MessageLink[] {
  return collectLinks(parseBody(body, html));
}

/**
 * Arbre d'un message : sa mise en forme HTML, sinon son texte lu comme du
 * Markdown. Si la mise en forme échoue, son texte brut : un message piégé ne
 * doit jamais empêcher d'afficher les autres.
 */
function parseBody(body: string, html?: string | null): RichNode[] {
  try {
    return html ? parseHtml(html) : parseMarkdown(body);
  } catch (error) {
    console.warn("mise en forme d'un message impossible", error);
    return [node("p", body.split("\n").flatMap((line, i) => (i ? [node("br"), line] : [line])))];
  }
}

/** Erreur pendant l'affichage d'un message : elle n'emporte que lui, montré en texte brut. */
class BodyBoundary extends Component<{ body: string; children: ReactNode }, { failed: boolean }> {
  state = { failed: false };

  static getDerivedStateFromError() {
    return { failed: true };
  }

  componentDidUpdate(previous: { body: string }) {
    if (this.state.failed && previous.body !== this.props.body) this.setState({ failed: false });
  }

  render() {
    if (!this.state.failed) return this.props.children;
    return (
      <div className="md">
        <p style={{ whiteSpace: "pre-wrap" }}>{this.props.body}</p>
      </div>
    );
  }
}

/** Texte sans mise en forme, où les adresses web sont des liens : la description d'un canal (#2006). */
export function LinkedText({ text }: { text: string }) {
  const nodes = useMemo(() => linkedLines(text.replace(/\r\n?/g, "\n")), [text]);
  return <>{render(nodes, "t")}</>;
}

/**
 * Corps d'un message : sa mise en forme HTML s'il en a une (envoyée par Tchap,
 * Element ou Alpaga), sinon son texte lu comme du Markdown. `after` : ce qui
 * suit le texte, d'après ses liens (cartes Visio, Docs…).
 */
export function RichBody(props: Parameters<typeof FormattedBody>[0]) {
  return (
    <BodyBoundary body={props.body}>
      <FormattedBody {...props} />
    </BodyBoundary>
  );
}

function FormattedBody({
  body,
  html,
  prefix,
  after,
}: {
  body: string;
  html?: string | null;
  prefix?: ReactNode;
  after?: (links: MessageLink[], targets: MessageTarget[]) => ReactNode;
}) {
  const nodes = useMemo(() => parseBody(body, html), [body, html]);
  const me = useStore((s) => (s.session.kind === "ready" ? s.session.displayName : ""));
  const hl = useMemo(() => mentionMatcher(me), [me]);
  const wantsLinks = !!after;
  const links = useMemo(() => (wantsLinks ? collectLinks(nodes) : []), [nodes, wantsLinks]);
  const targets = useMemo(() => (wantsLinks ? collectTargets(nodes) : []), [nodes, wantsLinks]);
  return (
    <>
      <div className="md">
        {prefix}
        {render(nodes, "m", hl)}
      </div>
      {after?.(links, targets)}
    </>
  );
}
