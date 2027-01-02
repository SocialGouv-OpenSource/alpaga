// Un texte mis en forme collé dans la zone de saisie devient du Markdown (#1775) : un tableau de
// tableur, ou le gras, l’italique, les listes et les liens d’un document.
//
// Ce HTML vient de n’importe où. Il est lu dans un document à part, jamais affiché : rien n’y
// tourne et rien n’en est chargé, images comprises. Il n’en sort que du texte, où ce qui serait lu
// comme du Markdown sans en être est échappé.

import { textShowsDestination } from "./links";
import { FENCE, MAX_MARKDOWN, parseMarkdown, SAFE_URL, type RichNode } from "./markdown";
import { parsePermalink } from "./permalinks";

export interface RichPaste {
  markdown: string;
  /** Commence, finit par autre chose que du texte : une ligne vide le sépare de ce qui est déjà là. */
  apart: [boolean, boolean];
  /** Finit par un tableau : la ligne tapée juste après en serait une ligne de plus. */
  table: boolean;
}

/** Au-delà, le texte se colle brut : le lire prendrait un temps que l’on sentirait. */
const MAX_HTML = 2_000_000;
const MAX_CELLS = 5_000;
const MAX_COLUMNS = 100;

interface Style {
  bold?: boolean;
  italic?: boolean;
  strike?: boolean;
  code?: boolean;
  href?: string;
  /** Écrit sans se voir : en taille zéro, ou invisible. Un élément dedans peut se voir de nouveau. */
  tiny?: boolean;
  unseen?: boolean;
}
interface Run extends Style {
  text: string;
}
interface Block {
  text: string;
  kind: "p" | "line" | "item" | "h" | "table" | "pre" | "other";
  /** Quelque chose que le texte brut perdrait : gras, lien, liste… */
  rich: boolean;
  /** Une ligne vide le précède. */
  gap?: boolean;
}

/** Jamais lus : ce qui n’est pas du texte, et les boutons d’une page. */
const SKIPPED = ["script", "style", "title", "template", "head", "svg", "math", "object", "iframe", "select", "button", "noscript"];
/** Un bloc qui n’en est pas un paragraphe : ses voisins sont à la ligne, sans ligne vide. */
const LINES = new Set([
  "div", "section", "article", "header", "footer", "main", "aside", "nav", "address", "figure", "figcaption",
  "dl", "dt", "dd", "li", "form", "fieldset", "details", "summary", "center", "caption", "tr",
]);
const FILE = /^(?:docx?|docm|dotx|xlsx?|xlsm|pptx?|pdf|od[tsp]|rtf|txt|csv|zip|png|jpe?g|gif|svg|webp|html?|json|xml|md|msg|eml|ics|mp[34]|mov)$/i;
const MONOSPACE = /mono|courier|consolas|menlo|monaco/i;

const tagOf = (el: Element) => el.tagName.toLowerCase();
const styleOf = (el: Element) => (el as HTMLElement).style as CSSStyleDeclaration | undefined;

/** Le style d’un passage : sa balise, puis ce que dit son attribut `style` (Google Docs, Word). */
function styled(el: Element, around: Style): Style {
  const own = shownIn(el, around);
  const tag = tagOf(el);
  if (tag === "b" || tag === "strong") own.bold = true;
  if (tag === "i" || tag === "em") own.italic = true;
  if (tag === "s" || tag === "del" || tag === "strike") own.strike = true;
  if (tag === "code" || tag === "kbd" || tag === "samp" || tag === "tt") own.code = true;
  const css = styleOf(el);
  if (css?.fontWeight) own.bold = /^bold/.test(css.fontWeight) || Number(css.fontWeight) >= 600;
  if (css?.fontStyle) own.italic = /^(?:italic|oblique)/.test(css.fontStyle);
  if (/line-through/.test(`${css?.textDecoration} ${css?.textDecorationLine}`)) own.strike = true;
  if (tag === "a") own.href = linkOf(el);
  return own;
}

/** Une adresse web ou e-mail. Une personne citée reste du texte : collée, elle n’est pas prévenue. */
function linkOf(el: Element): string | undefined {
  const href = el.getAttribute("href")?.trim() ?? "";
  if (!SAFE_URL.test(href) || parsePermalink(href)?.kind === "user") return undefined;
  // Une espace insécable s’y écrit sur deux octets, que `encodeURIComponent` connaît ; il laisse les parenthèses.
  return href.replace(/[\s()<>\\|]/g, (c) => (/[()]/.test(c) ? `%${c.charCodeAt(0).toString(16)}` : encodeURIComponent(c)));
}

/** Masqué, avec tout ce qu’il contient. */
const hidden = (el: Element) =>
  styleOf(el)?.display === "none" || el.hasAttribute("hidden") || /mso-hide:\s*all/i.test(el.getAttribute("style") ?? "");

/** Ce qui se voit dans cet élément : une taille zéro ou l’invisibilité passent à ce qu’il contient. */
function shownIn(el: Element, around: Style): Style {
  const own = { ...around };
  const css = styleOf(el);
  const size = css?.fontSize ?? "";
  if (Number.parseFloat(size) === 0) own.tiny = true;
  // « 120 % » de zéro reste zéro.
  else if (size && !/^(?:inherit|unset|smaller|larger)$|%$|[^r]em$/.test(size)) own.tiny = false;
  const visibility = css?.visibility;
  if (visibility === "hidden" || visibility === "collapse") own.unseen = true;
  else if (visibility === "visible") own.unseen = false;
  return own;
}

// ------------------------------------------------------------------ texte

/** Échappe ce que le Markdown lirait dans un texte ordinaire, et rien de plus : il reste lisible. */
function escaped(text: string, inLabel: boolean): string {
  const tildes = (text.match(/~/g)?.length ?? 0) > 1;
  const brackets = inLabel || /\]\(|\]:/.test(text);
  // Dans le texte d’un lien, une adresse n’est que du texte : ses crochets le fermeraient.
  return (inLabel ? [text] : text.split(/(https?:\/\/[^\s<>]+)/i))
    .map((part, i) =>
      i % 2
        ? part
        : part.replace(/[\\`*_~[\]<&]/g, (c, at: number) => {
            const before = part[at - 1] ?? " ";
            const rest = part.slice(at + 1);
            const needed =
              c === "\\" ? /^[!-/:-@[-`{-~]/.test(rest) || !rest
              : c === "*" ? /\S/.test(before) || /^\S/.test(rest)
              : c === "_" ? !(/[\p{L}\p{N}]$/u.test(part.slice(0, at)) && /^[\p{L}\p{N}]/u.test(rest))
              : c === "~" ? tildes
              : c === "[" || c === "]" ? brackets
              : c === "<" ? /^[a-z/!?]/i.test(rest)
              : c === "&" ? /^#?\w+;/.test(rest)
              : true;
            return needed ? `\\${c}` : c;
          }),
    )
    .join("");
}

/** Le blanc du début, le texte, le blanc de la fin. */
function edges(text: string): [string, string, string] {
  const start = text.trimStart();
  const inside = start.trimEnd();
  return [text.slice(0, text.length - start.length), inside, start.slice(inside.length)];
}

/** `text` entre deux marques, qui ne touchent jamais un blanc : sinon elles se liraient telles quelles. */
function marked(text: string, mark: string): string {
  const [before, inside, after] = edges(text);
  return inside ? `${before}${mark}${inside}${mark}${after}` : text;
}

/** Les passages voisins de même style, d’un seul tenant. */
function grouped<T>(runs: Run[], key: (run: Run) => T): [T, Run[]][] {
  const out: [T, Run[]][] = [];
  for (const run of runs) {
    const last = out[out.length - 1];
    if (last && last[0] === key(run)) last[1].push(run);
    else out.push([key(run), [run]]);
  }
  return out;
}

const sameStyle = (run: Run) => [!!run.bold, !!run.italic, !!run.strike, !!run.code, run.href].join(" ");
const textOf = (runs: Run[]) => runs.map((run) => run.text).join("");

/**
 * Le texte du lien se lit-il comme une autre adresse que la sienne ? Collé, ce lien tromperait au
 * nom de l’agent : il ne reste que son texte. Un nom de fichier, « rapport.pdf », n’en est pas une.
 */
function misleads(label: string, href: string): boolean {
  // Un caractère invisible au milieu d’une adresse ne la cache pas.
  const text = label.replace(/\p{Cf}/gu, "").trim();
  const addresses = (text.match(/(?:https?:\/\/|www\.)[^\s<>"«»]+/gi) ?? []).map((found) => found.replace(/[.,;:!?)\]}”’']+$/, ""));
  const host = /^(?:[\p{L}\p{N}-]+\.)+(\p{L}{2,})(?::\d+)?(?:[/?#]\S*)?$/u.exec(text);
  if (/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(text) || (host && !FILE.test(host[1]))) addresses.push(text);
  return addresses.some((address) => !textShowsDestination(address, href));
}

/** `marks` : avec le gras, l’italique, le barré et le code ; les liens y sont toujours. */
function written(runs: Run[], marks: boolean, inLabel = false): string {
  const inside = (key: "bold" | "italic" | "strike", mark: string, inner: (runs: Run[]) => string) => (some: Run[]) =>
    grouped(some, (run) => marks && !!run[key])
      .map(([on, part]) => (on ? marked(inner(part), mark) : inner(part)))
      .join("");
  const plain = (some: Run[]) =>
    grouped(some, (run) => marks && !!run.code && !run.text.includes("`"))
      .map(([code, part]) => (code ? marked(textOf(part), "`") : escaped(textOf(part), inLabel)))
      .join("");
  // « _ » pour l’italique : dans du gras, « *** » ne se relirait pas.
  const text = inside("bold", "**", inside("strike", "~~", inside("italic", "_", plain)));
  if (inLabel) return text(runs);
  return grouped(runs, (run) => run.href)
    .map(([href, part]) => {
      const shown = textOf(part);
      if (!href || !shown.trim()) return text(part);
      const bare = (url: string) => url.replace(/^mailto:/i, "").replace(/\/$/, "");
      if (bare(shown.trim()) === bare(href)) return shown;
      if (misleads(shown, href)) return text(part);
      const [before, label, after] = edges(written(part, marks, true));
      const line = label.split("\n").map((some) => some.trim()).filter(Boolean).join(" ");
      return `${before}[${line}](${href})${after}`;
    })
    .join("");
}

const read = (nodes: RichNode[]): string => nodes.map((n) => (typeof n === "string" ? n : n.tag === "br" ? " " : read(n.children))).join("");
const squeezed = (text: string) => text.replace(/\s+/g, "");

/**
 * Le Markdown d’une ligne ou d’un paragraphe. Il est relu : là où les règles du Markdown ne
 * prendraient pas une marque (au milieu d’un mot, contre une ponctuation), elle s’afficherait telle
 * quelle. Ce passage perd alors sa mise en forme, jamais un caractère.
 */
function inlineMarkdown(runs: Run[]): string {
  const rich = written(runs, true);
  const same = squeezed(read(parseMarkdown(rich))) === squeezed(textOf(runs));
  return same ? rich : written(runs, false);
}

/** Les « # » de la fin d’un titre, que le Markdown prendrait pour sa fermeture. */
const headingEnd = (line: string) => line.replace(/(^|\s)(?=#+$)/, "$1\\");

/** Un début de ligne que le Markdown lirait comme un titre, une liste, une citation ou un trait. */
const lineStart = (line: string) =>
  line.replace(/^(\d{1,9})([.)])(?=\s|$)/, "$1\\$2").replace(/^(?=#{1,6}(?:\s|$)|>|[-+*](?:\s|$)|={2,}\s*$|-{2,}\s*$)/, "\\");

/** Le texte d’un bloc de code, sans ce qui ne s’y voit pas. */
function seen(el: Element, around: Style): string {
  const inner = (child: ChildNode) => {
    if (child.nodeType === Node.TEXT_NODE) return around.tiny || around.unseen ? "" : (child.textContent ?? "");
    if (child.nodeType !== Node.ELEMENT_NODE || hidden(child as Element)) return "";
    return seen(child as Element, shownIn(child as Element, around));
  };
  return Array.from(el.childNodes, inner).join("");
}

// ------------------------------------------------------------------ blocs

const indentOf = (block: Block) => block.text.length - block.text.trimStart().length;
/** Juste sous un texte, seule une liste qui commence à 1 s’ouvre : les autres veulent une ligne vide. */
const opensLate = (before: Block, block: Block) =>
  /^ *(?!1\. )\d+\. /.test(block.text) && block.kind === "item" && (before.kind !== "item" || indentOf(block) > indentOf(before));

class Reader {
  blocks: Block[] = [];
  private runs: Run[] = [];
  private gap = false;
  /** Les niveaux ouverts d’une liste de Word, chacun avec la largeur de sa puce. */
  private levels: { level: number; width: number }[] = [];

  add(text: string, style: Style) {
    if (!style.tiny && !style.unseen) this.runs.push({ ...style, text });
  }

  /** Clôt le paragraphe en cours ; `prefix` : les « # » d’un titre. */
  flush(kind: "p" | "line" | "h" = "line", prefix = "") {
    const parts = paragraphs(this.runs);
    // « <div><br></div> » : une ligne vide, dans un courriel.
    if (!parts.length && this.runs.some((run) => run.text === "\n")) this.gap = true;
    this.runs = [];
    for (const runs of parts) {
      const text = inlineMarkdown(runs);
      const rich = text !== written(runs.map(({ text }) => ({ text })), false);
      if (kind === "h") this.push({ kind, rich: true, text: prefix + headingEnd(text.replace(/\n/g, " ")) });
      else this.push({ kind: parts.length > 1 ? "p" : kind, rich, text: text.split("\n").map(lineStart).join("\n") });
    }
  }

  private push(block: Block) {
    if (block.kind !== "item") this.levels = [];
    this.blocks.push({ ...block, gap: this.gap });
    this.gap = false;
  }

  children(el: Element, style: Style) {
    for (const child of Array.from(el.childNodes)) {
      if (child.nodeType === Node.TEXT_NODE) this.add((child.textContent ?? "").replace(/[ \t\r\n\f]+/g, " "), style);
      else if (child.nodeType === Node.ELEMENT_NODE) this.element(child as Element, style);
    }
  }

  element(el: Element, outside: Style) {
    if (hidden(el)) return;
    const around = shownIn(el, outside);
    const tag = tagOf(el);
    const css = el.getAttribute("style") ?? "";
    if (tag === "br") return this.add("\n", {});
    // Une image n’est jamais chargée ; un emoji en image (Teams, Tchap) garde son caractère.
    if (tag === "img") {
      const alt = el.getAttribute("alt") ?? "";
      return /^\p{Extended_Pictographic}/u.test(alt) ? this.add(alt, around) : undefined;
    }
    // Word : une liste est une suite de paragraphes, chacun avec son niveau et sa puce écrite.
    const level = /mso-list:\s*l\d+\s+level(\d)/i.exec(css)?.[1];
    if (level) {
      this.flush();
      const mark = Array.from(el.querySelectorAll("span")).find((s) => /mso-list:\s*ignore/i.test(s.getAttribute("style") ?? ""));
      // « 2.1. » est le premier de son niveau : seul son dernier nombre compte.
      const number = /^\s*(?:(?:\d{1,9}\.)*(\d{1,9})[.)]?|[a-z]{1,4}[.)])(?!\S)/i.exec(mark?.textContent ?? "");
      mark?.remove();
      return this.wordItem(el, around, number ? `${number[1] ?? 1}. ` : "- ", Number(level));
    }
    const heading = /^h([1-6])$/.exec(tag)?.[1];
    if (heading) {
      this.flush();
      // Un titre est déjà en gras.
      this.children(el, { ...around, bold: false });
      for (const run of this.runs) run.bold = false;
      return this.flush("h", `${"#".repeat(Number(heading))} `);
    }
    switch (tag) {
      case "ul":
      case "ol":
        this.flush();
        return this.list(el, around, "");
      case "table":
        this.flush();
        return this.table(el as HTMLTableElement, around);
      case "pre": {
        this.flush();
        const code = seen(el, around).replace(/\r\n?/g, "\n").replace(/^\n|\n$/g, "");
        const fence = "`".repeat(Math.max(3, ...(code.match(/`+/g) ?? []).map((run) => run.length + 1)));
        if (code.trim()) this.push({ rich: true, kind: "pre", text: `${fence}\n${code}\n${fence}` });
        return;
      }
      case "blockquote": {
        this.flush();
        const inside = new Reader();
        inside.children(el, around);
        inside.flush();
        const text = inside.text().replace(/^/gm, "> ").replace(/^> $/gm, ">");
        if (inside.blocks.length) this.push({ rich: true, kind: "other", text });
        return;
      }
      case "hr":
        this.flush();
        if (this.blocks.length) this.push({ rich: true, kind: "other", text: "---" });
        return;
      case "td":
      case "th":
        // Un tableau de mise en page : ses cellules se suivent.
        this.children(el, around);
        return this.flush();
    }
    const block = tag === "p" ? "p" : LINES.has(tag) ? "line" : null;
    if (block) this.flush();
    this.children(el, styled(el, around));
    if (block) this.flush(block);
  }

  private list(el: Element, around: Style, indent: string) {
    const ordered = tagOf(el) === "ol";
    let number = Math.max(0, Math.min(Number.parseInt(el.getAttribute("start") ?? "1", 10) || 1, 99_999));
    // Sans élément avant elle, une liste imbriquée n’est en retrait de rien.
    let mark = "";
    this.levels = [];
    for (const child of Array.from(el.children)) {
      if (hidden(child)) continue;
      // Word et Google Docs posent la liste imbriquée à côté de l’élément, pas dedans.
      if (/^[uo]l$/.test(tagOf(child))) this.list(child, around, indent + " ".repeat(mark.length));
      else {
        mark = ordered ? `${number++}. ` : "- ";
        this.item(child, around, mark, indent);
      }
    }
  }

  /**
   * Un élément d’une liste de Word, en retrait de ceux qui le précèdent seulement : copiée à partir
   * de son deuxième niveau, ou quand elle en saute un, elle aurait trop de retrait et deviendrait du code.
   */
  private wordItem(el: Element, around: Style, mark: string, level: number) {
    const outer = this.levels.filter((open) => open.level < level);
    const before = this.blocks.length;
    this.item(el, around, mark, " ".repeat(outer.reduce((sum, open) => sum + open.width, 0)));
    if (this.blocks.length > before) this.levels = [...outer, { level, width: mark.length }];
  }

  private item(el: Element, around: Style, mark: string, indent: string) {
    const inside = new Reader();
    inside.children(el, styled(el, around));
    inside.flush();
    const content = inside.blocks.reduce(
      (out, block, i) => out + (i ? (opensLate(inside.blocks[i - 1], block) ? "\n\n" : "\n") : "") + block.text,
      "",
    );
    if (!content) return;
    const text = `${mark}${content.replace(/\n(?!\n)/g, `\n${" ".repeat(mark.length)}`)}`;
    this.push({ rich: true, kind: "item", text: text.replace(/^(?=.)/gm, indent) });
  }

  private table(el: HTMLTableElement, around: Style) {
    const grid = el.querySelector("table") ? null : cellsOf(el);
    if (!grid) return this.children(el, around);
    if (el.caption) {
      this.children(el.caption, around);
      this.flush("p");
    }
    const row = (cells: (Element | null)[], head: boolean) =>
      `| ${cells.map((cell) => (cell ? cellText(cell, around, head) : "")).join(" | ")} |`;
    const lines = grid.map((cells, i) => row(cells, i === 0));
    lines.splice(1, 0, `| ${grid[0].map(() => "---").join(" | ")} |`);
    this.push({ rich: true, kind: "table", text: lines.join("\n") });
  }

  text(): string {
    return this.blocks.reduce((out, block, i) => {
      const before = this.blocks[i - 1];
      const same = before && before.kind === block.kind && !block.gap;
      const close = same && (block.kind === "line" || (block.kind === "item" && !opensLate(before, block)));
      return out + (i ? (close ? "\n" : "\n\n") : "") + block.text;
    }, "");
  }
}

/** Les paragraphes d’un texte, sans blanc en double ni au bord d’une ligne. Les insécables restent. */
function paragraphs(runs: Run[]): Run[][] {
  const out: Run[][] = [[]];
  let breaks = 0;
  let space: Run | null = null;
  const put = (style: Run, text: string) => {
    const line = out[out.length - 1];
    const last = line[line.length - 1];
    if (last && grouped([last, style], sameStyle).length === 1) last.text += text;
    else line.push({ ...style, text });
  };
  for (const run of runs) {
    for (const c of run.text) {
      if (c === "\n") breaks++;
      else if (c === " ") space ??= run;
      else {
        if (out[out.length - 1].length) {
          if (breaks > 1) out.push([]);
          else if (breaks) put({ text: "" }, "\n");
          else if (space) put(space, " ");
        }
        put(run, c);
        breaks = 0;
        space = null;
      }
    }
  }
  return out.filter((line) => textOf(line).trim());
}

// ------------------------------------------------------------------ tableaux

/**
 * Les cellules d’un tableau, ligne par ligne, celles qui sont fusionnées dans leur première case.
 * Rien s’il n’a qu’une ligne ou qu’une colonne : une cellule copiée seule est un texte, pas un tableau.
 */
function cellsOf(el: HTMLTableElement): (Element | null)[][] | null {
  const grid: (Element | null | undefined)[][] = [];
  const rows = Array.from(el.rows).filter((row) => !hidden(row));
  if (rows.length > MAX_CELLS) return null;
  for (const [r, row] of rows.entries()) {
    grid[r] ??= [];
    let c = 0;
    for (const cell of Array.from(row.cells)) {
      if (hidden(cell)) continue;
      while (grid[r][c] !== undefined) c++;
      const width = cell.colSpan || 1;
      const height = Math.max(1, Math.min(cell.rowSpan || 1, rows.length - r));
      if (c + width > MAX_COLUMNS) return null;
      for (let y = 0; y < height; y++) for (let x = 0; x < width; x++) (grid[r + y] ??= [])[c + x] = x || y ? null : cell;
      c += width;
    }
  }
  const full = (cell: Element | null | undefined) => !!cell && !!(cell.textContent ?? "").trim();
  // Une colonne ou une feuille entière sélectionnée : la fin vide ne se colle pas.
  while (grid.length && !grid[grid.length - 1].some(full)) grid.pop();
  const columns = grid.reduce((most, row) => row.reduce((last, cell, c) => (full(cell) ? Math.max(last, c + 1) : last), most), 0);
  if (grid.length < 2 || columns < 2 || grid.length * columns > MAX_CELLS) return null;
  return grid.map((row) => Array.from({ length: columns }, (_, c) => row[c] ?? null));
}

/** Une cellule tient sur une ligne : ses retours deviennent des espaces, ses barres sont échappées. */
function cellText(cell: Element, around: Style, head: boolean): string {
  const runs: Run[] = [];
  const walk = (el: Element, style: Style) => {
    for (const child of Array.from(el.childNodes)) {
      if (child.nodeType === Node.TEXT_NODE && !style.tiny && !style.unseen) runs.push({ ...style, text: (child.textContent ?? "").replace(/[ \t\r\n\f]+/g, " ") });
      if (child.nodeType !== Node.ELEMENT_NODE || hidden(child as Element)) continue;
      const inner = child as Element;
      const tag = tagOf(inner);
      const block = tag === "br" || tag === "p" || LINES.has(tag);
      if (block) runs.push({ text: " " });
      walk(inner, styled(inner, style));
      if (block) runs.push({ text: " " });
    }
  };
  // La ligne et le corps du tableau peuvent être invisibles, pas seulement la cellule.
  const row = cell.parentElement;
  const outside = [row?.parentElement, row].reduce((style, el) => (el ? shownIn(el, style) : style), around);
  walk(cell, styled(cell, outside));
  // L’en-tête est déjà en gras.
  if (head) for (const run of runs) run.bold = false;
  return inlineMarkdown(paragraphs(runs).flat()).trim().replace(/\|/g, "\\|");
}

// ------------------------------------------------------------------ entrée

/** Du code copié d’un éditeur : ses couleurs et ses italiques ne sont pas une mise en forme. */
function isCode(body: HTMLElement): boolean {
  const first = body.firstElementChild;
  const css = first && styleOf(first);
  return !!css && /^pre/.test(css.whiteSpace) && MONOSPACE.test(css.fontFamily);
}

/** Le Markdown d’un collage ; rien s’il n’a pas de mise en forme à garder : le texte brut convient. */
export function richPaste(html: string): RichPaste | null {
  if (!html || html.length > MAX_HTML) return null;
  const { body } = new DOMParser().parseFromString(html, "text/html");
  if (isCode(body)) return null;
  body.querySelectorAll(SKIPPED.join()).forEach((el) => el.remove());
  // Trop long, Alpaga n’afficherait pas la mise en forme (`parseMarkdown`). Les insécables comptent.
  if ((body.textContent ?? "").replace(/[ \t\r\n\f]+/g, "").length > MAX_MARKDOWN) return null;
  const reader = new Reader();
  reader.children(body, {});
  reader.flush();
  const { blocks } = reader;
  const markdown = reader.text();
  if (!blocks.length || markdown.length > MAX_MARKDOWN) return null;
  const [only] = blocks;
  const last = blocks[blocks.length - 1];
  if (blocks.length === 1 && (only.kind === "h" || only.kind === "pre")) return null;
  if (!blocks.some((block) => block.rich)) return null;
  const apart = (block: Block) => block.kind !== "p" && block.kind !== "line";
  return { markdown, apart: [apart(only), apart(last)], table: last.kind === "table" };
}

/** Le curseur est-il dans un bloc de code ouvert ? Le texte s’y colle tel quel. */
export const inFence = (before: string) => before.split("\n").filter((line) => FENCE.test(line)).length % 2 === 1;

/** Le début d’une sélection qui reste hors du lien : les blancs, et la puce, le numéro ou le « # » de la ligne. */
const LEAD = /^\s*(?:(?:[-*+]|\d+[.)]|#{1,6}|>)\s+)*/;
/** Une adresse, ou du code : collé dessus, le presse-papiers les remplace. */
const REPLACED = /^(?:(?:https?:\/\/|www\.)\S+|`[\s\S]*`)$/i;

/** Les adresses des liens de ce Markdown qui ont un texte à eux : une adresse nue s’affiche aussi en lien. */
const hrefs = (nodes: RichNode[]): string[] =>
  nodes.flatMap((n) => {
    if (typeof n === "string") return [];
    const href = n.attrs && "href" in n.attrs ? String(n.attrs.href) : null;
    return [...(href !== null && read(n.children) !== href ? [href] : []), ...hrefs(n.children)];
  });

/**
 * Une adresse web seule, collée sur un texte choisi : « [texte](adresse) » (#2005). Null si elle doit
 * le remplacer, comme d’habitude : sur plusieurs lignes, ou si le résultat, relu, ne s’affiche pas en
 * lien (dans du code, dans un autre lien). Un texte qui montre une autre adresse n’en devient pas
 * l’étiquette.
 */
export function linkPaste(pasted: string, before: string, selected: string, after: string): string | null {
  const address = pasted.trim();
  const start = LEAD.exec(selected)![0];
  const label = selected.slice(start.length).trimEnd();
  if (!/^https?:\/\/[^\s<>"]+$/i.test(address) || !label || label.includes("\n") || REPLACED.test(label) || misleads(read(parseMarkdown(label)), address)) return null;
  const link = `${start}[${label}](${address})${selected.slice(start.length + label.length)}`;
  const now = hrefs(parseMarkdown(before + selected + after));
  const then = hrefs(parseMarkdown(before + link + after));
  const same = (all: string[]) => all.filter((href) => href === address).length;
  return then.length === now.length + 1 && same(then) === same(now) + 1 ? link : null;
}

/** Ce qui s’insère entre le texte d’avant et celui d’après, avec les lignes vides qu’il faut. */
export function insertion({ markdown, apart, table }: RichPaste, before: string, after: string): string {
  const missing = (breaks: string) => "\n".repeat(Math.max(0, 2 - breaks.length));
  const start = apart[0] && before.trim() ? missing(/\n*$/.exec(before)![0]) : "";
  const end = (apart[1] && after.trim()) || table ? missing(/^\n*/.exec(after)![0]) : "";
  return start + markdown + end;
}
