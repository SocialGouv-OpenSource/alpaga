// Passer à la ligne dans une liste ou une citation (#2007) : la puce, le numéro suivant ou « > »
// s’écrit, et un élément vide s’efface.

import { inFence } from "./richPaste";

/** Le début d’une ligne : ses « > », puis un retrait et une puce ou un numéro. */
const PREFIX = /^((?:[ \t]*>[ \t]?)*)(?:([ \t]*)(?:([-*+])|(\d{1,9})([.)]))([ \t]+))?/;

/** Ce qui remplace le texte de `start` à `end` ; le curseur suit `text`. */
interface Edit {
  start: number;
  end: number;
  text: string;
}

/**
 * Ce que passer à la ligne au curseur `caret` change de plus qu’un retour à la ligne, ou null. Sur
 * un élément vide, on sort de la liste : une ligne vide en sépare la suite, que le Markdown lirait
 * sinon comme la fin du dernier élément.
 */
export function nextLine(value: string, caret: number): Edit | null {
  const before = value.slice(0, caret);
  const start = before.lastIndexOf("\n") + 1;
  const line = before.slice(start);
  const [prefix, quote, indent, bullet, number, sign, space] = PREFIX.exec(line)!;
  if (!prefix || inFence(before)) return null;
  const rest = value.slice(caret).split("\n", 1)[0];
  if (!line.slice(prefix.length).trim() && !rest.trim()) {
    // Rien au-dessus, ou déjà une ligne vide.
    const apart = /(?:^|\n)[ \t]*\n$|^$/.test(before.slice(0, start));
    return { start, end: caret + rest.length, text: apart ? "" : "\n" };
  }
  const marker = bullet ?? (number && `${Number(number) + 1}${sign}`);
  return { start: caret, end: caret, text: `\n${quote}${marker ? indent + marker + space : ""}` };
}
