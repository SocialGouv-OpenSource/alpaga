// Un tableau de message copié pour un tableur (#2011) : en HTML, et en texte à tabulations.
// Ses cellules viennent d'un autre membre : aucune ne doit devenir une formule une fois collée.

import type { RichElement, RichNode } from "./markdown";

/** Mise en forme gardée dans une cellule ; le reste n'y laisse que son texte. */
const KEPT = new Set(["strong", "b", "em", "i", "del", "s", "code"]);

const escapeHtml = (s: string) =>
  s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

/** Une cellule tient sur une ligne : ni tabulation ni retour, qui en ferait une autre cellule. */
const flat = (s: string) => s.replace(/[\s\u0000-\u001f\u007f]+/g, " ");

/** Un nombre, un montant, un pourcentage ou un téléphone, avec son signe : il reste tel quel. */
const NUMBER = /^[+-]\s?\d[\d\s.,]*[%€$]?$/;

/**
 * Ce qu'un tableur lirait comme une formule, y compris après des caractères invisibles ou avec
 * un signe en pleine chasse. L'apostrophe mise devant en fait un texte : c'est la parade
 * conseillée par l'OWASP (« CSV Injection »). Un signe seul n'est pas une formule.
 */
export function isFormula(text: string): boolean {
  const start = text.replace(/^[\s\p{Cf}\p{Cc}]+/u, "").trimEnd();
  return start.length > 1 && /^[=+\-@\uff1d\uff0b\uff0d\uff20]/.test(start) && !NUMBER.test(start);
}

/** Blocs qu'une cellule peut contenir : mis sur une seule ligne, une espace les sépare. */
const BLOCKS = new Set(
  "p div h1 h2 h3 h4 h5 h6 blockquote ul ol li pre details summary table caption thead tbody tfoot tr th td".split(" "),
);

/** Nom qu'Alpaga montre pour une personne ou un canal cité, s'il le connaît. */
export type MentionName = (mention: RichElement) => string | null;

/** Une cellule sur une seule ligne, telle qu'elle se lit à l'écran. */
function inline(nodes: RichNode[], nameOf: MentionName): RichNode[] {
  return nodes.flatMap((n): RichNode[] => {
    if (typeof n === "string") return [n];
    if (n.tag === "br" || n.tag === "hr") return [" "];
    if (n.tag === "img") return [n.attrs?.alt ?? ""];
    if (n.tag === "task") return [n.attrs?.done ? "[x] " : "[ ] "];
    // Masqué à l'écran, il ne part pas en clair dans un tableur.
    if (n.tag === "spoiler") return ["[texte masqué]"];
    // Comme la pastille : le nom connu d'Alpaga, pas celui que l'auteur a choisi.
    const name = n.tag === "mention" ? nameOf(n) : null;
    const children = name === null ? inline(n.children, nameOf) : [name];
    return BLOCKS.has(n.tag) ? [" ", ...children, " "] : [{ ...n, children }];
  });
}

const cellText = (nodes: RichNode[]): string => nodes.map((n) => (typeof n === "string" ? n : cellText(n.children))).join("");

function cellHtml(nodes: RichNode[]): string {
  return nodes
    .map((n) => {
      if (typeof n === "string") return escapeHtml(flat(n));
      const inner = cellHtml(n.children);
      const href = n.attrs?.href;
      if ((n.tag === "a" || n.tag === "mention") && href) return `<a href="${escapeHtml(href)}">${inner}</a>`;
      return KEPT.has(n.tag) ? `<${n.tag}>${inner}</${n.tag}>` : inner;
    })
    .join("");
}

/** Les lignes du tableau : chacune, ses cellules. */
function rowsOf(nodes: RichNode[]): { head: boolean; children: RichNode[] }[][] {
  return nodes.flatMap((n) => {
    if (typeof n === "string") return [];
    if (n.tag !== "tr") return rowsOf(n.children);
    return [n.children.flatMap((c) => (typeof c === "string" || (c.tag !== "th" && c.tag !== "td") ? [] : [{ head: c.tag === "th", children: c.children }]))];
  });
}

/** Le contenu d'un tableau, prêt pour le presse-papiers. */
export function tableForClipboard(nodes: RichNode[], nameOf: MentionName = () => null): { html: string; text: string } {
  const html: string[] = [];
  const text: string[] = [];
  for (const row of rowsOf(nodes)) {
    const cells = row.map(({ head, children }) => {
      const cell = inline(children, nameOf);
      const plain = flat(cellText(cell)).trim();
      const guard = isFormula(plain) ? "'" : "";
      const tag = head ? "th" : "td";
      return {
        html: `<${tag}>${guard}${cellHtml(cell).trim()}</${tag}>`,
        // Un guillemet en tête ouvrirait, pour un tableur, une cellule qui avale les suivantes.
        text: plain.startsWith('"') ? `"${plain.replace(/"/g, '""')}"` : guard + plain,
      };
    });
    html.push(`<tr>${cells.map((c) => c.html).join("")}</tr>`);
    text.push(cells.map((c) => c.text).join("\t"));
  }
  return { html: `<table>${html.join("")}</table>`, text: text.join("\n") };
}
