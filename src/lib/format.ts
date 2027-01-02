const PALETTE = ["#7A4FD6", "#1F7A5C", "#B4501F", "#2B5CD6", "#A3326B", "#3D6B8C", "#6B5B1F", "#0E7490"];

/** Rang stable dérivé d'un identifiant, dans la palette des avatars. */
function paletteIndex(id: string): number {
  let hash = 0;
  for (const char of id) hash = (hash * 31 + char.charCodeAt(0)) | 0;
  return Math.abs(hash) % PALETTE.length;
}

/** Couleur stable dérivée d'un identifiant. */
export function colorFor(id: string): string {
  return PALETTE[paletteIndex(id)];
}

/**
 * Couleur du nom d'un auteur (#1008) : la variable CSS de la même teinte que son avatar,
 * ajustée par thème pour 4,5:1 au moins sur les fonds des messages (styles.css).
 */
export function nameColor(id: string): string {
  return `var(--name-${paletteIndex(id)})`;
}

const SMALL_WORDS = new Set(["de", "du", "des", "la", "le", "les", "l", "d", "et", "à", "au", "aux", "en", "pour"]);

export function initials(name: string): string {
  const all = name
    .replace(/^[#@!]/, "")
    .split(/[\s._'’:-]+/)
    // Un mot sans lettre ni chiffre (tiret long, « & »…) ne donne pas d’initiale.
    .filter((w) => /[\p{L}\p{N}]/u.test(w));
  const significant = all.filter((w) => !SMALL_WORDS.has(w.toLowerCase()));
  const words = significant.length ? significant : all;
  if (words.length === 0) return "?";
  const letters = words.length === 1 ? words[0].slice(0, 2) : words[0][0] + words[1][0];
  return letters.toUpperCase();
}

const timeFormat = new Intl.DateTimeFormat("fr-FR", { hour: "2-digit", minute: "2-digit" });

export const formatTime = (ts: number) => timeFormat.format(ts);

const dayMonthFormat = new Intl.DateTimeFormat("fr-FR", { day: "numeric", month: "long" });

/** Fin de « Ne pas déranger » (#645) : « jusqu’à 15:30 », « jusqu’à demain 09:00 », ou sans fin. */
export function doNotDisturbEnd(until: number | null, now = Date.now()): string {
  if (until === null) return "jusqu’à ce que vous l’arrêtiez";
  const day = (ts: number) => new Date(ts).toDateString();
  const tomorrow = new Date(now);
  tomorrow.setDate(tomorrow.getDate() + 1);
  if (day(until) === day(now)) return `jusqu’à ${formatTime(until)}`;
  if (day(until) === tomorrow.toDateString()) return `jusqu’à demain ${formatTime(until)}`;
  return `jusqu’au ${dayMonthFormat.format(until)} à ${formatTime(until)}`;
}

/** Le silence en cours (#645, #1813) et sa fin : « Ne pas déranger jusqu’à 15:30 », ou les heures choisies. */
export const quietText = ({ until, scheduled }: { until: number | null; scheduled: boolean }, now = Date.now()) =>
  `${scheduled ? "Hors de vos heures, pas de notification" : "Ne pas déranger"} ${doNotDisturbEnd(until, now)}`;

/** Demain à 9 h, heure de l’appareil : la fin de « Ne pas déranger » la plus demandée (#645). */
export function tomorrowAtNine(now = Date.now()): number {
  const d = new Date(now);
  d.setDate(d.getDate() + 1);
  d.setHours(9, 0, 0, 0);
  return d.getTime();
}

/** Le prochain lundi à 9 h : dans une semaine si l’on est lundi. */
export function mondayAtNine(now = Date.now()): number {
  const d = new Date(now);
  d.setDate(d.getDate() + ((8 - d.getDay()) % 7 || 7));
  d.setHours(9, 0, 0, 0);
  return d.getTime();
}

const fullDateFormat = new Intl.DateTimeFormat("fr-FR", { weekday: "long", day: "numeric", month: "long", year: "numeric" });

/**
 * Date complète d’un message, pour l’infobulle de son heure (#506) : « vendredi 18 décembre
 * 2026 à 14:32 ». Le jour et l’heure sont assemblés ici : d’un moteur à l’autre, `Intl` ne les
 * relie pas de la même façon (« à », virgule ou rien).
 */
export const formatFullDate = (ts: number) => `${fullDateFormat.format(ts)} à ${formatTime(ts)}`;

const startOfDay = (d: Date) => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();

export function formatDay(ts: number): string {
  const date = new Date(ts);
  const today = new Date();
  const days = Math.round((startOfDay(today) - startOfDay(date)) / 86_400_000);
  if (days === 0) return "Aujourd’hui";
  if (days === 1) return "Hier";
  return new Intl.DateTimeFormat("fr-FR", {
    weekday: "long",
    day: "numeric",
    month: "long",
    year: date.getFullYear() === today.getFullYear() ? undefined : "numeric",
  }).format(date);
}

export function formatRelative(ts: number): string {
  const seconds = Math.max(0, (Date.now() - ts) / 1000);
  if (seconds < 60) return "à l’instant";
  if (seconds < 3600) return `il y a ${Math.floor(seconds / 60)} min`;
  if (seconds < 86_400) return `il y a ${Math.floor(seconds / 3600)} h`;
  return `le ${new Intl.DateTimeFormat("fr-FR", { day: "numeric", month: "short" }).format(ts)}`;
}

export const plural = (n: number, one: string, many: string) => `${n} ${n > 1 ? many : one}`;

/**
 * Caractères de contrôle du sens d’écriture (propriété Unicode Bidi_Control) : marques
 * (U+061C, U+200E, U+200F), enchâssements et forçages (U+202A à U+202E), isolements
 * (U+2066 à U+2069).
 */
const BIDI_CONTROLS = /\p{Bidi_Control}/gu;

/**
 * De quoi déplacer le texte qui l’entoure sur la même ligne : un caractère de contrôle
 * du sens d’écriture, ou une lettre d’une écriture de droite à gauche (hébreu, arabe,
 * syriaque, thâna, n’ko…, leurs formes de présentation, et celles du plan supplémentaire).
 */
const MAY_REORDER = /[\p{Bidi_Control}\u0590-\u08ff\ufb1d-\ufdff\ufe70-\ufeff\u{10800}-\u{10fff}\u{1e800}-\u{1efff}]/u;

/**
 * Texte venu des autres à isoler du nôtre (#333). Sans lettre d’une écriture de droite à
 * gauche ni caractère de contrôle, il ne peut pas déplacer notre texte, écrit de gauche à
 * droite : il reste tel quel.
 */
export const needsIsolation = (text: string) => MAY_REORDER.test(text);

/**
 * Texte venu des autres, sans ses caractères de contrôle du sens d’écriture, pour
 * le texte brut que la page ne peut pas isoler dans un `<bdi>`, comme une infobulle
 * (#333). Les lettres arabes ou hébraïques restent.
 */
export const stripBidiControls = (text: string) => text.replace(BIDI_CONTROLS, "");

/**
 * Caractères qui ne s’affichent pas, ou seulement comme un blanc : espaces, contrôles C0
 * et C1 (#468, U+0085 compris, que `\s` oublie), caractères « Default_Ignorable_Code_Point »
 * d’Unicode (contrôles du sens d’écriture, U+200B, U+2060, U+FEFF, U+3164…) et braille vide
 * (U+2800). La règle `readable` du moteur (#381), sur la même liste
 * (caracteres-invisibles.json, #448).
 */
const INVISIBLE = /[\s\p{Cc}\p{Default_Ignorable_Code_Point}\u2800]/gu;

/** Un nom qu’on peut lire : il lui reste un caractère visible (#381, #437). */
export const hasVisibleText = (name: string) => name.replace(INVISIBLE, "").length > 0;

/** Un caractère invisible quelque part : ni un nom de modèle ni une clé n’en contiennent (`has_hidden` du moteur). */
export const hasInvisible = (text: string) => text.replace(INVISIBLE, "").length !== text.length;

/** « Julie, Karim et Sophie ». */
export function frenchList(items: string[]): string {
  if (items.length < 2) return items.join("");
  return `${items.slice(0, -1).join(", ")} et ${items[items.length - 1]}`;
}

export const sameDay = (a: number, b: number) => startOfDay(new Date(a)) === startOfDay(new Date(b));

/**
 * Première ligne de la citation de repli d’une réponse : elle cite l’identifiant Matrix de l’auteur
 * du message cité, « > <@auteur:serveur> », ou « > * <@auteur:serveur> » pour une action citée.
 * Les blancs sont ceux du moteur (Unicode, U+FEFF compris).
 */
const REPLY_FALLBACK = /^> (?:\* )?<@[^\s\u0085<>:]+:[^\s\u0085<>]+>/;

/**
 * Retire l’ancienne citation de réponse en tête d’un message : sa première ligne (`REPLY_FALLBACK`),
 * les lignes citées qui la suivent, puis les lignes vides. Elle se reconnaît à sa forme, quelle que
 * soit la relation, comme dans le moteur (`strip_reply_fallback`) : les deux essaient les exemples
 * de `citation-de-repli.json`. Toute autre ligne citée a été tapée, et reste.
 */
export function stripReplyFallback(body: string): string {
  // Une seule ligne : pas de citation de repli, toujours suivie de la réponse (règle de ruma).
  if (!REPLY_FALLBACK.test(body) || !body.includes("\n")) return body;
  const lines = body.split("\n");
  let i = 0;
  while (i < lines.length && lines[i].startsWith(">")) i++;
  while (i < lines.length && lines[i] === "") i++;
  return lines.slice(i).join("\n");
}

export function errorText(error: unknown): string {
  if (typeof error === "string") return error;
  if (error instanceof Error) return error.message;
  return "Erreur inattendue.";
}

/** Minuscules sans accents, pour les recherches. */
export const fold = (text: string) =>
  text
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "")
    .toLowerCase();

/**
 * Retire de la fin du texte les caractères que `what` reconnaît, un par un. Une boucle plutôt
 * qu'une expression `…+$` : le temps de calcul reste proportionnel à la longueur (#1336).
 */
export function trimEndOf(text: string, what: RegExp): string {
  let end = text.length;
  while (end > 0 && what.test(text[end - 1])) end--;
  return text.slice(0, end);
}

/** Nom affiché sans le « [Organisation] » que Tchap ajoute à la fin ; vide s'il n'y a que cela. */
export function withoutOrganisation(name: string): string {
  const text = name.trim();
  if (!text.endsWith("]")) return text;
  // Le premier « [ » après le « ] » précédent : une organisation ne contient pas de « ] ».
  const open = text.indexOf("[", text.slice(0, -1).lastIndexOf("]") + 1);
  return open < 0 ? text : text.slice(0, open).trimEnd();
}

const LINE_END = /[\n\r\u2028\u2029]/;

/**
 * Puces de liste en début de ligne : « - », « * » ou « • » deviennent « • », sans les blancs ni
 * les lignes vides qui les entourent. Lu mot par mot, pour un temps de calcul borné (#1336).
 */
function plainBullets(text: string): string {
  // Mots aux rangs pairs, blancs aux rangs impairs ; un texte qui commence par des blancs
  // commence par un mot vide.
  const parts = text.split(/(\s+)/);
  let out = "";
  // Les blancs avant le mot : déjà retirés s'ils suivaient une puce.
  let taken = false;
  for (let i = 0; i < parts.length; i += 2) {
    const before = i > 0 ? parts[i - 1] : "";
    const start = i === 0 || (i === 2 && !parts[0]);
    const cut = before.search(LINE_END);
    const lineStart = start || (taken ? LINE_END.test(before.slice(-1)) : cut >= 0);
    if (/^[-*•]$/.test(parts[i]) && parts[i + 1] && lineStart) {
      out += `${taken || start ? "" : before.slice(0, cut + 1)}• `;
      taken = true;
    } else {
      out += (taken ? "" : before) + parts[i];
      taken = false;
    }
  }
  return out;
}

/** « [texte](adresse) » devient « texte ». Une seule lecture du texte, sans retour en arrière (#1336). */
function plainLinks(text: string): string {
  const stops = /[)\s]/g;
  let out = "";
  let from = 0; // début de ce qui reste à écrire
  let open = text.indexOf("["); // premier « [ » depuis le dernier « ] » ou le dernier lien
  let stop = -1; // première parenthèse fermante, ou premier blanc, après l'adresse
  for (let close = text.indexOf("]"); open >= 0 && close >= 0; close = text.indexOf("]", close + 1)) {
    if (close < from) continue;
    let next = close + 1;
    if (open < close - 1 && text[close + 1] === "(") {
      if (stop < close + 2) {
        stops.lastIndex = close + 2;
        stop = stops.exec(text)?.index ?? text.length;
      }
      if (text[stop] === ")" && stop > close + 2) {
        out += text.slice(from, open) + text.slice(open + 1, close);
        from = next = stop + 1;
      }
    }
    if (open < next) open = text.indexOf("[", next);
  }
  return out + text.slice(from);
}

/** Texte brut pour les aperçus (cartes, résultats) : sans balises Markdown. */
export function plainPreview(body: string): string {
  const text = stripReplyFallback(body)
    .replace(/```[a-z]*\n?/gi, "")
    .replace(/^ {0,3}(?:#{1,6}|>)\s+/gm, "")
    .replace(/\*\*([^*]+)\*\*/g, "$1")
    .replace(/~~([^~]+)~~/g, "$1")
    .replace(/(^|[^\w*`])\*([^\s*`](?:[^*`\n]*[^\s*`])?)\*(?![\w*])/g, "$1$2")
    .replace(/(^|[^\w`])_([^\s_`](?:[^_`\n]*[^\s_`])?)_(?!\w)/g, "$1$2")
    .replace(/`([^`]+)`/g, "$1");
  return plainBullets(text)
    .replace(/\n{2,}/g, "\n")
    .trim();
}

/** Rappel d’un message (modification, suppression) : aperçu où « [texte](adresse) » devient « texte ». */
export function quotePreview(body: string): string {
  return plainLinks(plainPreview(body));
}

/**
 * Coordonnées d’une position partagée (#782), à la française : « 48,8584° N, 2,2945° E ».
 * Cinq décimales au plus, soit le mètre.
 */
export function formatCoordinates(latitude: number, longitude: number): string {
  const degrees = (value: number, positive: string, negative: string) =>
    `${Math.abs(value).toLocaleString("fr-FR", { maximumFractionDigits: 5 })}° ${value < 0 ? negative : positive}`;
  return `${degrees(latitude, "N", "S")}, ${degrees(longitude, "E", "O")}`;
}

/**
 * Précision d’une position partagée (#881), en mètres : « à 30 m près », l’espace insécable
 * avant l’unité. Rien si l’envoyeur ne l’a pas donnée.
 */
export function formatUncertainty(meters: number | null): string | null {
  if (!meters || meters < 0) return null;
  return `à ${Math.max(1, Math.round(meters)).toLocaleString("fr-FR")}\u00a0m près`;
}

/** Adresse de la position sur OpenStreetMap (#782), ouverte seulement au clic. */
export function mapLink(latitude: number, longitude: number): string {
  return `https://www.openstreetmap.org/?mlat=${latitude}&mlon=${longitude}#map=16/${latitude}/${longitude}`;
}

/** Durée d’un son, en secondes : « 0:07 », « 2:15 ». */
export function clock(seconds: number): string {
  const whole = Math.floor(seconds);
  return `${Math.floor(whole / 60)}:${String(whole % 60).padStart(2, "0")}`;
}

/** La même, pour le lecteur d’écran : « 7 secondes », « 2 minutes 15 secondes ». */
export function spokenTime(seconds: number): string {
  const whole = Math.floor(seconds);
  const count = (n: number, unit: string) => `${n} ${unit}${n > 1 ? "s" : ""}`;
  const minutes = Math.floor(whole / 60);
  const rest = whole % 60;
  if (!minutes) return count(rest, "seconde");
  return rest ? `${count(minutes, "minute")} ${count(rest, "seconde")}` : count(minutes, "minute");
}
