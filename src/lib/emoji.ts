// Emoji du sélecteur (#264) : noms et mots-clés en français d’emojibase-data, codes à la
// Mattermost (« :+1: ») pour l’aperçu et la recherche. Les données ne sont chargées qu’à la
// première ouverture du sélecteur. Les emojis trop récents pour le système, qui
// s’afficheraient en carrés vides (sous Windows 10, par exemple), sont écartés.

import type { CompactEmoji } from "emojibase";
import { inCode } from "./emoticones";
import { fold } from "./format";

export interface Emoji {
  unicode: string;
  /** Nom en français : « pouce vers le haut ». */
  label: string;
  /** Codes à la Mattermost, sans les deux-points : « +1 », « thumbsup ». */
  codes: string[];
  group: number;
  /** Version d’Emoji où il est apparu : 0.6 pour 👍, 12 pour 🤏. */
  version: number;
  /** Mots du nom, pliés pour la recherche. */
  name: string[];
  /** Mots-clés et codes, pliés. */
  tags: string[];
  /** Les cinq teintes de peau (#792), de la plus claire à la plus foncée, si le système les dessine. */
  skins?: string[];
}

/** Catégories, dans l’ordre d’Unicode. Les « composants » (couleurs de peau seules) n’en sont pas. */
export const GROUPS: readonly { id: number; name: string; icon: string }[] = [
  { id: 0, name: "Smileys et émotions", icon: "🙂" },
  { id: 1, name: "Personnes et corps", icon: "👋" },
  { id: 3, name: "Animaux et nature", icon: "🐻" },
  { id: 4, name: "Nourriture et boissons", icon: "🍔" },
  { id: 5, name: "Voyages et lieux", icon: "✈️" },
  { id: 6, name: "Activités", icon: "⚽" },
  { id: 7, name: "Objets", icon: "💡" },
  { id: 8, name: "Symboles", icon: "🔣" },
  { id: 9, name: "Drapeaux", icon: "🏁" },
];

/** Pliage pour la recherche : sans accents ni majuscules ; « œ » s’écrit « oe ». */
export const searchFold = (text: string) => fold(text).replace(/œ/g, "oe").replace(/æ/g, "ae");

const words = (text: string) => searchFold(text).split(/[^\p{L}\p{N}+]+/u).filter(Boolean);

/** Modificateurs de teinte d'Unicode, de la peau claire à la peau foncée. */
const MODIFIERS = ["1F3FB", "1F3FC", "1F3FD", "1F3FE", "1F3FF"];

/**
 * Les cinq teintes d'un emoji, une seule teinte par variante (🤝🏽, pas 🫱🏻‍🫲🏿) ; aucune si l'une
 * manque ou si le système ne la dessinerait pas (🤝🏻 date d'Emoji 14, 🤝 d'Emoji 3).
 */
function uniformSkins(e: CompactEmoji, drawn: (hexcode: string) => boolean): string[] | undefined {
  if (!e.skins) return undefined;
  const skins = MODIFIERS.map((modifier) =>
    e.skins?.find((s) => {
      const mods = s.hexcode.split("-").filter((part) => MODIFIERS.includes(part));
      return mods.length > 0 && mods.every((m) => m === modifier);
    }),
  );
  return skins.every((s) => s && drawn(s.hexcode)) ? skins.map((s) => s!.unicode) : undefined;
}

/** Les emoji à proposer, dans l’ordre d’Unicode, sans ceux d’une version plus récente que `maxVersion`. */
export function buildEmoji(
  data: readonly CompactEmoji[],
  codes: Readonly<Record<string, string | string[]>>,
  versions: Readonly<Record<string, readonly string[]>>,
  maxVersion = Infinity,
): Emoji[] {
  const versionOf = new Map<string, number>();
  for (const [version, list] of Object.entries(versions)) for (const hex of list) versionOf.set(hex, Number(version));
  const drawn = (hexcode: string) => (versionOf.get(hexcode) ?? 0) <= maxVersion;
  return data
    .filter((e) => e.group !== undefined && e.group !== 2 && drawn(e.hexcode))
    .sort((a, b) => (a.order ?? 0) - (b.order ?? 0))
    .map((e) => {
      const own = codes[e.hexcode];
      const list = own === undefined ? [] : Array.isArray(own) ? own : [own];
      return {
        unicode: e.unicode,
        label: e.label,
        codes: list,
        group: e.group ?? 0,
        version: versionOf.get(e.hexcode) ?? 0,
        name: words(e.label),
        tags: [...(e.tags ?? []).flatMap(words), ...list.map((code) => code.toLowerCase())],
        ...(uniformSkins(e, drawn) ? { skins: uniformSkins(e, drawn) } : {}),
      };
    });
}

/** 3 au début du nom, 2 au début d’un autre mot du nom, 1 au début d’un mot-clé ou d’un code. */
function score(e: Emoji, term: string): number {
  if (e.name.join(" ").startsWith(term)) return 3;
  if (e.name.some((w) => w.startsWith(term))) return 2;
  return e.tags.some((w) => w.startsWith(term)) ? 1 : 0;
}

/** Les plus courants dans une messagerie : à égalité, ils passent devant (« coeur » : ❤️ d’abord). */
export const COMMON_EMOJI: readonly string[] = [
  "👍", "❤️", "😂", "🙂", "😀", "😊", "😉", "😅", "🎉", "🙏",
  "👏", "😢", "🔥", "✅", "👀", "💯", "🤔", "😍", "👋", "🚀",
];

/**
 * Les emoji dont chaque mot cherché commence un mot du nom, un mot-clé ou un code : les meilleurs
 * d’abord. À égalité, ceux de `preferred` (les récents, puis les courants), puis les plus anciens,
 * souvent les plus connus (« pouce » : 👍 avant 🤏).
 */
export function searchEmoji(list: readonly Emoji[], query: string, limit = 135, preferred: readonly string[] = []): Emoji[] {
  const terms = searchFold(query.replace(/:/g, " ")).split(/\s+/).filter(Boolean);
  if (!terms.length) return [];
  const found: { e: Emoji; points: number; at: number }[] = [];
  list.forEach((e, at) => {
    let points = 0;
    for (const term of terms) {
      const one = score(e, term);
      if (!one) return;
      points += one;
    }
    found.push({ e, points, at });
  });
  const rank = new Map<string, number>();
  preferred.forEach((unicode, i) => {
    if (!rank.has(unicode)) rank.set(unicode, i);
  });
  const first = (e: Emoji) => rank.get(e.unicode) ?? preferred.length;
  return found
    .sort((a, b) => b.points - a.points || first(a.e) - first(b.e) || a.e.version - b.e.version || a.at - b.at)
    .slice(0, limit)
    .map((f) => f.e);
}

/** Devant le deux-points d’un code : rien, un blanc ou une ouverture (« (:smile »). */
const TYPING = /(?:^|[\s([{«"“])(:([\p{L}\p{N}_+-]{2,40}))$/u;
const COMPLETE = /(?:^|[\s([{«"“]):([\p{L}\p{N}_+-]+):$/u;

/**
 * Une heure écrite avec une espace, ordinaire ou insécable (« 14 :30 ») : un nombre, l’espace,
 * puis un nom qui commence par deux chiffres (#2051). Même règle dans la version terminal.
 */
const HOUR = /\d[^\S\r\n]+:\d\d[^:]*$/u;

/**
 * Code « :nom: » en cours de frappe, comme dans Mattermost (#286) : un deux-points en début
 * de mot, puis deux lettres au moins (« :po »). Jamais dans du code, dans une heure
 * (« 10:30 », « 10 :30 ») ni dans une adresse (« https:// »).
 */
export function emojiQuery(text: string, cursor: number): { start: number; query: string } | null {
  const before = text.slice(0, cursor);
  const found = TYPING.exec(before);
  if (!found || HOUR.test(before)) return null;
  const start = cursor - found[1].length;
  return inCode(text, start) ? null : { start, query: found[2] };
}

const byCode = new WeakMap<readonly Emoji[], Map<string, Emoji>>();

/** Les codes de la liste, en minuscules, avec leur emoji : construits une fois par liste. */
function codeIndex(list: readonly Emoji[]): Map<string, Emoji> {
  let index = byCode.get(list);
  if (!index) {
    index = new Map(list.flatMap((e) => e.codes.map((code) => [code.toLowerCase(), e] as const)));
    byCode.set(list, index);
  }
  return index;
}

/** Le code complet qui finit juste avant `end` (« :thumbsup: »), s’il est connu, en début de mot et hors du code. */
export function emojiCodeBefore(text: string, end: number, list: readonly Emoji[]): { start: number; emoji: Emoji } | null {
  const found = COMPLETE.exec(text.slice(0, end));
  if (!found) return null;
  const emoji = codeIndex(list).get(found[1].toLowerCase());
  const start = end - found[1].length - 2;
  return emoji && !inCode(text, start) ? { start, emoji } : null;
}

/** Devant le deux-points d’un code, comme pendant la frappe : rien, un blanc ou une ouverture. */
const OPENING = /(?:^|[\s([{«"“])$/u;
/** Blancs, apostrophes, tirets et soulignés : ce que la correction du clavier ajoute ou retire. */
const SEPARATORS = /[\s'’_-]/gu;
const letters = (text: string) => text.replace(SEPARATORS, "").toLowerCase();

/**
 * Code fermé après une correction du clavier du téléphone (#227). Tapé « :thumbsup », il
 * devient « :thumbs up: » au deux-points final, sous Android comme sur l’iPhone. Si les
 * lettres restent les mêmes, c’est le code tel qu’il a été tapé (`typed`, d’`emojiQuery`)
 * qui compte : son emoji, s’il est connu, prend la place de tout ce qui va du deux-points
 * d’ouverture à `end`.
 */
export function correctedCodeBefore(
  text: string,
  end: number,
  typed: { start: number; query: string },
  list: readonly Emoji[],
): { start: number; emoji: Emoji } | null {
  const { start, query } = typed;
  if (end - start < 3 || text[start] !== ":" || text[end - 1] !== ":") return null;
  const between = text.slice(start + 1, end - 1);
  if (/[:\n]/.test(between) || letters(between) !== letters(query) || !OPENING.test(text.slice(0, start))) return null;
  const emoji = codeIndex(list).get(query.toLowerCase());
  return emoji && !inCode(text, start) ? { start, emoji } : null;
}

/**
 * « +:+1: » ou « +👍 » envoyé seul, comme dans Mattermost (#740) : l’emoji de la réaction à
 * mettre au dernier message, au lieu d’envoyer le texte. Sinon, `null`.
 */
export function reactionShortcut(text: string, list: readonly Emoji[] | null): string | null {
  const typed = text.trim();
  if (!typed.startsWith("+") || typed.length < 2) return null;
  const rest = typed.slice(1);
  if (onlyEmoji(rest)) return rest;
  const code = /^:([^:\s]+):$/.exec(rest);
  return (code && list && codeIndex(list).get(code[1].toLowerCase())?.unicode) || null;
}

const EMOJI_ONLY = /^(?:\p{Extended_Pictographic}|\p{Emoji_Component})+$/u;
const PICTURE = /\p{Extended_Pictographic}|\p{Regional_Indicator}|\u20e3/u;

/** Rien que des emojis (teintes, drapeaux et séquences compris) : ni lettres ni blancs. */
export function onlyEmoji(text: string): boolean {
  return EMOJI_ONLY.test(text) && PICTURE.test(text);
}

// Un emoji : drapeau (deux lettres régionales), touche (1️⃣), ou pictogramme avec sa
// teinte, ses variantes et ses séquences (👨‍👩‍👧, 🏴󠁧󠁢󠁳󠁣󠁴󠁿).
const ONE_EMOJI =
  /\p{Regional_Indicator}{2}|[#*0-9]\uFE0F?\u20E3|\p{Extended_Pictographic}[\uFE0F\p{Emoji_Modifier}\u{E0020}-\u{E007F}]*(?:\u200D\p{Extended_Pictographic}[\uFE0F\p{Emoji_Modifier}]*)*/gu;

/**
 * Un message fait seulement d’un à trois emojis, blancs permis entre eux (#791) :
 * il s’affiche en grand, comme dans Mattermost et Element.
 */
export function jumboEmoji(text: string): boolean {
  const compact = text.replace(/\s+/g, "");
  if (!onlyEmoji(compact)) return false;
  const count = compact.match(ONE_EMOJI)?.length ?? 0;
  return count >= 1 && count <= 3;
}

/**
 * L’emoji de la barre de suggestions du clavier a pris la place du code en cours de frappe
 * (#227) : Gboard remplace « thumbsup » par « 👍 » et laisse le deux-points (« : 👍 »).
 * `inserted` est ce que le clavier vient d’insérer. Rend ce qui doit remplacer le texte du
 * deux-points d’ouverture à `end` : les emojis, sans le deux-points ni le blanc qui le suit.
 */
export function keyboardEmojiForCode(
  text: string,
  end: number,
  typed: { start: number },
  inserted: string,
): { start: number; text: string } | null {
  const { start } = typed;
  const emoji = inserted.trim();
  if (!onlyEmoji(emoji) || text[start] !== ":" || !OPENING.test(text.slice(0, start))) return null;
  const rest = text.slice(start + 1, end);
  return rest.trim() === emoji && !inCode(text, start) ? { start, text: rest.trimStart() } : null;
}

const RECENTS_KEY = "alpaga.emojiRecents";
/** Deux lignes du sélecteur. */
const RECENTS_MAX = 18;

/** Les derniers emoji choisis, le plus récent d’abord : gardés sur l’appareil. */
export function recentEmoji(): string[] {
  try {
    const stored: unknown = JSON.parse(localStorage.getItem(RECENTS_KEY) ?? "[]");
    return Array.isArray(stored) ? stored.filter((u): u is string => typeof u === "string").slice(0, RECENTS_MAX) : [];
  } catch {
    return [];
  }
}

export function rememberEmoji(unicode: string) {
  const next = [unicode, ...recentEmoji().filter((u) => u !== unicode)].slice(0, RECENTS_MAX);
  try {
    localStorage.setItem(RECENTS_KEY, JSON.stringify(next));
  } catch {
    // Stockage local indisponible : pas de récents.
  }
}

/** Teintes de peau (#792) : 0, le jaune sans teinte, puis de la plus claire à la plus foncée. */
export const TONES = [
  "Par défaut",
  "Peau claire",
  "Peau moyennement claire",
  "Peau légèrement mate",
  "Peau mate",
  "Peau foncée",
] as const;
/** La main levée dans chaque teinte : l'aperçu du choix. */
export const TONE_HANDS = ["✋", "✋🏻", "✋🏼", "✋🏽", "✋🏾", "✋🏿"] as const;

const TONE_KEY = "alpaga.emojiTeinte";

/** La teinte choisie, gardée sur l'appareil : 0 à 5. */
export function emojiTone(): number {
  try {
    const tone = Number(localStorage.getItem(TONE_KEY) ?? 0);
    return Number.isInteger(tone) && tone >= 0 && tone < TONES.length ? tone : 0;
  } catch {
    return 0;
  }
}

export function setEmojiTone(tone: number) {
  try {
    localStorage.setItem(TONE_KEY, String(tone));
  } catch {
    // Stockage local indisponible : la teinte vaut pour cette fois.
  }
}

/** L'emoji dans la teinte `tone`, s'il en a ; sinon tel quel. */
export function toned(e: Emoji, tone = emojiTone()): string {
  return (tone > 0 && e.skins?.[tone - 1]) || e.unicode;
}

/** Où chercher les témoins : les visages d’abord, puis animaux, nourriture, personnes… Jamais un symbole. */
const SAMPLE_GROUPS = [0, 3, 4, 1, 5, 6, 7];

/**
 * Trois emoji témoins par version, en couleur partout, d’un seul caractère si possible. Un témoin
 * gris passerait pour absent : ♟️ cachait sur Mac tous les emojis d’Emoji 11 et après.
 */
export function versionSamples(
  data: readonly CompactEmoji[],
  versions: Readonly<Record<string, readonly string[]>>,
): [number, string[]][] {
  const byHex = new Map(data.map((e) => [e.hexcode, e]));
  const rank = (e: CompactEmoji) => SAMPLE_GROUPS.indexOf(e.group ?? -1);
  const joined = (e: CompactEmoji) => Number(e.hexcode.includes("-"));
  return Object.entries(versions).flatMap(([version, list]): [number, string[]][] => {
    const pool = list.flatMap((hex) => byHex.get(hex) ?? []).filter((e) => rank(e) >= 0);
    pool.sort((a, b) => rank(a) - rank(b) || joined(a) - joined(b) || (a.order ?? 0) - (b.order ?? 0));
    return pool.length ? [[Number(version), pool.slice(0, 3).map((e) => e.unicode)]] : [];
  });
}

/**
 * Version d’emoji la plus récente que le système dessine en couleur et d’un seul tenant
 * (une séquence inconnue s’affiche en deux emoji côte à côte) : une version compte dès qu’un de
 * ses témoins passe. L’infini si l’on ne peut pas le savoir : pas de canevas, ou pas de police
 * d’emoji en couleur.
 */
export function maxSupportedVersion(samples: readonly (readonly [number, readonly string[]])[]): number {
  const size = 40;
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = size;
  let found: CanvasRenderingContext2D | null = null;
  try {
    found = canvas.getContext("2d", { willReadFrequently: true });
  } catch {
    found = null;
  }
  if (!found) return Infinity;
  const ctx = found;
  ctx.font = `28px "Apple Color Emoji", "Segoe UI Emoji", "Noto Color Emoji", sans-serif`;
  ctx.textBaseline = "top";
  ctx.fillStyle = "#000";
  const colored = (text: string) => {
    ctx.clearRect(0, 0, size, size);
    ctx.fillText(text, 0, 4);
    const d = ctx.getImageData(0, 0, size, size).data;
    for (let i = 0; i < d.length; i += 4) if (d[i + 3] > 0 && (d[i] !== d[i + 1] || d[i + 1] !== d[i + 2])) return true;
    return false;
  };
  if (!colored("😀")) return Infinity;
  const one = ctx.measureText("😀").width;
  // Emoji 5.0 (2017) et avant : partout.
  let max = 5;
  for (const [version, texts] of [...samples].sort((a, b) => a[0] - b[0])) {
    if (version <= max) continue;
    if (!texts.some((text) => colored(text) && ctx.measureText(text).width <= one * 1.5)) break;
    max = version;
  }
  return max;
}

let loading: Promise<Emoji[]> | null = null;

/** Charge la liste une fois, à la première ouverture du sélecteur. */
export function loadEmoji(): Promise<Emoji[]> {
  loading ??= Promise.all([
    import("emojibase-data/fr/compact.json"),
    import("emojibase-data/en/shortcodes/iamcal.json"),
    import("emojibase-data/versions/emoji.json"),
  ])
    .then(([data, codes, versions]) => {
      const max = maxSupportedVersion(versionSamples(data.default, versions.default));
      return buildEmoji(data.default, codes.default, versions.default, max);
    })
    .catch((error: unknown) => {
      loading = null;
      throw error;
    });
  return loading;
}
