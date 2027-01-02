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

/** Ce que montre une balise sans texte ; rien pour les autres. */
function shownAs({ tag, attrs }: RichElement): string | null {
  if (tag === "br") return " ";
  if (tag === "img") return attrs?.alt ?? "";
  if (tag === "task") return attrs?.done ? "[x] " : "[ ] ";
  return null;
}

function cellText(nodes: RichNode[]): string {
  return nodes
    .map((n) => (typeof n === "string" ? n : (shownAs(n) ?? cellText(n.children))))
    .join("");
}

function cellHtml(nodes: RichNode[]): string {
  return nodes
    .map((n) => {
      if (typeof n === "string") return escapeHtml(flat(n));
      const shown = shownAs(n);
      if (shown !== null) return escapeHtml(flat(shown));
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
export function tableForClipboard(nodes: RichNode[]): { html: string; text: string } {
  const html: string[] = [];
  const text: string[] = [];
  for (const row of rowsOf(nodes)) {
    const cells = row.map(({ head, children }) => {
      const plain = flat(cellText(children)).trim();
      const guard = isFormula(plain) ? "'" : "";
      const tag = head ? "th" : "td";
      return {
        html: `<${tag}>${guard}${cellHtml(children).trim()}</${tag}>`,
        // Un guillemet en tête ouvrirait, pour un tableur, une cellule qui avale les suivantes.
        text: plain.startsWith('"') ? `"${plain.replace(/"/g, '""')}"` : guard + plain,
      };
    });
    html.push(`<tr>${cells.map((c) => c.html).join("")}</tr>`);
    text.push(cells.map((c) => c.text).join("\t"));
  }
  return { html: `<table>${html.join("")}</table>`, text: text.join("\n") };
}
