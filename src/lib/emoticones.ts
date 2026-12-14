// Raccourcis d’emoji tapés au clavier (#258) : « :) » devient 🙂 dès l’espace ou le retour
// à la ligne qui le suit, ou à l’envoi s’il finit le message. Les emoji sont ceux que
// Mattermost affiche pour les mêmes raccourcis : les agents en viennent.

/** Raccourci → emoji. Avec le nez (« :-) ») aussi, et l’apostrophe courbe que le Mac et
 *  l’iPhone mettent d’eux-mêmes (« :’( »). */
export const EMOTICONS: Readonly<Record<string, string>> = {
  ":)": "🙂",
  ":-)": "🙂",
  ":(": "🙁",
  ":-(": "🙁",
  ":'(": "😢",
  ":’(": "😢",
  ";)": "😉",
  ";-)": "😉",
  ":D": "😄",
  ":-D": "😄",
  ":P": "😛",
  ":-P": "😛",
  ":p": "😛",
  ":-p": "😛",
  "8)": "😎",
  "8-)": "😎",
  "<3": "❤️",
};

const LENGTHS = [...new Set(Object.keys(EMOTICONS).map((k) => k.length))].sort((a, b) => b - a);

export interface Emoticon {
  /** Début du raccourci dans le texte. */
  start: number;
  /** Fin du raccourci (exclue). */
  end: number;
  /** Le raccourci tel que tapé. */
  text: string;
  emoji: string;
}

/** Vrai si `pos` est dans un bloc de code (« ``` ») ou dans un code en ligne de sa ligne. */
export function inCode(text: string, pos: number): boolean {
  const before = text.slice(0, pos);
  if ((before.match(/^[ \t]*```/gm)?.length ?? 0) % 2 === 1) return true;
  const line = before.slice(before.lastIndexOf("\n") + 1);
  return (line.match(/`/g)?.length ?? 0) % 2 === 1;
}

/**
 * Le raccourci qui finit juste avant `end`, s’il est un mot à lui seul (rien ou un blanc
 * devant) et hors du code ; sinon rien. Le plus long l’emporte : « :-) » plutôt que « -) ».
 */
export function emoticonBefore(text: string, end: number): Emoticon | null {
  for (const length of LENGTHS) {
    const start = end - length;
    if (start < 0) continue;
    const shortcut = text.slice(start, end);
    const emoji = EMOTICONS[shortcut];
    if (!emoji) continue;
    if (start > 0 && !/\s/u.test(text[start - 1])) return null;
    return inCode(text, start) ? null : { start, end, text: shortcut, emoji };
  }
  return null;
}
