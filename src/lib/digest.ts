// Synthèse (#1022) : ce que l’écran tire de l’état du moteur. Non-lus, points regroupés par
// importance, libellés et ligne d’état. Titres, résumés et extraits viennent d’un modèle et de
// messages d’autres comptes : du texte brut, jamais mis en forme ni changé en lien.

import { formatTime, hasVisibleText, plural } from "./format";
import type { DigestEntry, DigestExclusion, DigestItem, DigestRun, DigestSource, DigestState } from "./types";

/** Avant la réponse du moteur, et après la déconnexion : rien d’activé, rien en mémoire. */
export const NO_DIGEST: DigestState = {
  userId: "",
  available: false,
  enabled: false,
  hasKey: false,
  pendingAddress: null,
  config: null,
  joinedRooms: [],
  pendingRooms: [],
  excludedRooms: [],
  entries: [],
  running: false,
  lastRun: null,
  seen: 0,
};

const isText = (value: unknown): value is string => typeof value === "string";

/** Les textes d’une source que l’écran coupe, mesure ou réduit en initiales : un seul qui manque lèverait une exception. */
const readableSource = (source: Partial<DigestSource> | null | undefined): boolean =>
  !!source && isText(source.roomName) && isText(source.sender) && isText(source.senderName) && isText(source.excerpt);

const EXCLUSIONS: readonly DigestExclusion[] = ["notJoined", "space", "direct", "external", "unknownRule"];
const isExclusion = (value: unknown): value is DigestExclusion => EXCLUSIONS.includes(value as DigestExclusion);

/**
 * Les listes de canaux que l’écran parcourt : chaque identifiant en texte, chaque raison connue.
 * Une raison inconnue est une erreur, pas un canal lu : l’écran le montrerait comme admis.
 */
const readableRooms = (digest: Partial<DigestState>): boolean =>
  Array.isArray(digest.joinedRooms) &&
  digest.joinedRooms.every((room) => !!room && isText(room.roomId) && (room.exclusion === null || isExclusion(room.exclusion))) &&
  Array.isArray(digest.pendingRooms) &&
  digest.pendingRooms.every(isText) &&
  Array.isArray(digest.excludedRooms) &&
  digest.excludedRooms.every((room) => !!room && isText(room.roomId) && isExclusion(room.reason)) &&
  (digest.pendingAddress === null || isText(digest.pendingAddress));

/** La dernière exécution : aucune, ou notée avec son erreur en texte (`null` quand elle a réussi). */
const readableRun = (run: unknown): boolean =>
  run === null || (typeof run === "object" && ((run as DigestRun).error === null || isText((run as DigestRun).error)));

/**
 * État reçu du moteur (réponse ou événement), relu avant d’entrer dans le magasin : une forme
 * inattendue est une erreur, pas un état vide. Sans frontière d’erreur, un tableau qui manque
 * ou un texte qui n’en est pas un viderait toute la page : les tableaux que l’écran parcourt
 * sont vérifiés jusqu’aux sources, et avec eux les textes qu’il passe à une fonction de texte.
 */
export function checkedDigest(reply: unknown): DigestState {
  const digest = reply as Partial<DigestState> | null | undefined;
  const lists =
    !!digest &&
    typeof digest === "object" &&
    Array.isArray(digest.entries) &&
    (digest.entries as Partial<DigestEntry>[]).every(
      (entry) =>
        !!entry &&
        Array.isArray(entry.items) &&
        entry.items.every((item) => !!item && Array.isArray(item.sources) && item.sources.every(readableSource)),
    );
  if (
    !lists ||
    !readableRooms(digest) ||
    !isText(digest.userId) ||
    typeof digest.seen !== "number" ||
    !readableRun(digest.lastRun)
  ) {
    throw new Error("réponse du moteur illisible.");
  }
  return digest as DigestState;
}

/**
 * Les phrases du moteur que la page reconnaît, à la lettre (`run.rs`). Une exécution arrêtée par
 * de nouveaux réglages, une nouvelle clé ou un canal ajouté ou écarté n’est pas un échec : elle
 * repart au prochain rythme, ou à « Actualiser ».
 */
export const DIGEST_STOPPED = "La synthèse a été arrêtée.";
/** Sans clé confirmée pour l’adresse : ni aperçu, ni liste des modèles, ni exécution. */
export const NO_CONFIRMED_KEY =
  "Aucune clé n'est confirmée pour cette adresse\u00a0: confirmez l'adresse et saisissez la clé dans la fenêtre de confirmation.";
/** Clé confirmée, mais aucun modèle choisi (#1670) : aucune exécution ne part. */
export const NO_MODEL = "Aucun modèle n'est choisi\u00a0: choisissez-en un dans les réglages de la Synthèse.";

/** La Synthèse activée sans clé confirmée pour l’adresse de ses réglages : rien ne s’écrit. */
export const NO_KEY_STATUS = "Aucune clé n’est confirmée pour cette adresse\u00a0: la Synthèse ne peut rien écrire.";
/** La fenêtre de confirmation attend l’agent. */
export const KEY_WAITING_STATUS =
  "La Synthèse attend sa clé\u00a0: confirmez l’adresse et saisissez la clé dans la fenêtre de confirmation. Rien ne s’écrit avant.";
/** Clé confirmée sans modèle : le service n’avait pas de DeepSeek, ou n’a pas répondu. */
export const NO_MODEL_STATUS = "Aucun modèle n’est choisi\u00a0: la Synthèse ne peut rien écrire.";

/** La Synthèse activée, sa clé confirmée, et aucun modèle choisi : il ne manque que lui. */
export const lacksModel = (digest: DigestState): boolean =>
  digest.enabled && digest.hasKey && digest.config?.service.model === "";

/** Ce que l’écran dit d’un canal que la synthèse ne lit pas. */
export function exclusionText(reason: DigestExclusion): string {
  switch (reason) {
    case "notJoined":
      return "vous ne l’avez pas rejoint";
    case "space":
      return "c’est un espace, pas un canal";
    case "direct":
      return "message direct, jamais lu";
    case "external":
      return "ouvert aux externes, jamais lu";
    case "unknownRule":
      return "règle d’accès pas encore connue";
  }
}

/** `Intl.Segmenter`, que les types du projet (ES2020) ne décrivent pas. */
type Segmenter = new (
  locale: string,
  options: { granularity: "grapheme" },
) => { segment(text: string): Iterable<{ segment: string; index: number }> };
const graphemes = new (Intl as unknown as { Segmenter: Segmenter }).Segmenter("fr", { granularity: "grapheme" });

/**
 * Coupe un texte venu d’ailleurs à `max` caractères au plus, entre deux caractères tels qu’on
 * les lit : ni un emoji composé (drapeau, profession), ni une lettre et son accent ne sont entamés.
 */
export function clip(text: string, max: number): string {
  if (text.length <= max) return text;
  let end = 0;
  // Le découpage avance à la demande : seul le début gardé est parcouru, pas tout le texte reçu.
  for (const { segment, index } of graphemes.segment(text)) {
    if (index + segment.length > max) break;
    end = index + segment.length;
  }
  return `${text.slice(0, end).trimEnd()}…`;
}

/**
 * Longueur gardée d’un extrait. Le contrat ne le borne pas, et son aperçu (`quotePreview`)
 * coûte le carré de sa longueur : un message fait pour cela figerait la vue à chaque rendu.
 */
export const EXCERPT_MAX = 500;

/** Longueur gardée d’une erreur : le service du modèle peut répondre une page entière. */
const ERROR_MAX = 500;

/** Titre d’une synthèse ou d’un point : sans caractère visible, il ne nommerait rien. */
export const digestTitle = (title: string): string =>
  typeof title === "string" && hasVisibleText(title) ? title : "Sans titre";

/** Date de la synthèse la plus récente, 0 sans synthèse : ce que la lecture de la vue confie au moteur. */
export const latestDigest = (digest: DigestState): number => digest.entries.reduce((max, e) => Math.max(max, e.ts), 0);

/** Combien de synthèses l’agent n’a pas encore vues. */
export const unreadDigests = (digest: DigestState): number => digest.entries.filter((e) => e.ts > digest.seen).length;

type Importance = DigestItem["importance"];

/** Les importances, de ce qui presse à ce qui informe, avec le titre de leur groupe. */
const IMPORTANCES: { importance: Importance; label: string }[] = [
  { importance: "act", label: "À traiter" },
  { importance: "important", label: "Important" },
  { importance: "info", label: "À savoir" },
];

export interface DigestGroup {
  importance: Importance;
  label: string;
  items: DigestItem[];
}

/**
 * Les points d’une synthèse par importance, dans l’ordre du modèle à l’intérieur d’un groupe ;
 * sans groupe vide. Un point d’une importance inconnue reste affiché, dans « À savoir ».
 */
export function groupItems(items: DigestItem[]): DigestGroup[] {
  const place = (item: DigestItem): Importance =>
    IMPORTANCES.some((g) => g.importance === item.importance) ? item.importance : "info";
  return IMPORTANCES.map((g) => ({ ...g, items: items.filter((i) => place(i) === g.importance) })).filter(
    (g) => g.items.length > 0,
  );
}

/** « 42 messages dans 6 canaux » : ce que le moteur a lu pour écrire la synthèse. */
export const coverage = (entry: DigestEntry): string =>
  `${plural(entry.messages, "message", "messages")} dans ${plural(entry.rooms, "canal", "canaux")}`;

const dayMonth = new Intl.DateTimeFormat("fr-FR", { day: "numeric", month: "long" });
const sameDay = (a: number, b: number) => new Date(a).toDateString() === new Date(b).toDateString();

/** « à 14:05 » le jour même, sinon « le 21 décembre à 14:05 ». */
const when = (ts: number, now: number) =>
  sameDay(ts, now) ? `à ${formatTime(ts)}` : `le ${dayMonth.format(ts)} à ${formatTime(ts)}`;

/** Période couverte : « le 22 décembre, de 09:00 à 11:45 », ou « du 21 décembre à 17:30 au 22 décembre à 09:30 ». */
export function period(entry: DigestEntry): string {
  if (sameDay(entry.from, entry.to)) {
    return `le ${dayMonth.format(entry.from)}, de ${formatTime(entry.from)} à ${formatTime(entry.to)}`;
  }
  return `du ${dayMonth.format(entry.from)} à ${formatTime(entry.from)} au ${dayMonth.format(entry.to)} à ${formatTime(entry.to)}`;
}

export interface DigestStatus {
  text: string;
  /** Une erreur : annoncée tout de suite (`alert`), et non à la suite du reste (`status`). */
  error: boolean;
  /** Aucune clé n’est confirmée pour l’adresse : la vue propose de la saisir. */
  needsKey?: boolean;
  /** Aucun modèle n’est choisi : la vue propose de le choisir. */
  needsModel?: boolean;
}

/**
 * Ligne d’état sous le titre : l’exécution en cours ; sinon, activée sans clé confirmée ou sans
 * modèle, que rien ne s’écrira, avant tout échec ; sinon l’échec de la dernière (`failure`, celui d’« Actualiser »,
 * passe avant celui que le moteur a noté) ; sinon la dernière vérification.
 */
export function digestStatus(digest: DigestState, failure: string | null, now = Date.now()): DigestStatus {
  if (digest.running) return { text: "Synthèse en cours…", error: false };
  if (digest.enabled && !digest.hasKey) {
    return { text: digest.pendingAddress !== null ? KEY_WAITING_STATUS : NO_KEY_STATUS, error: true, needsKey: true };
  }
  if (lacksModel(digest)) return { text: NO_MODEL_STATUS, error: true, needsModel: true };
  const error = failure ?? digest.lastRun?.error ?? null;
  // L’échec faute de clé, la clé confirmée depuis : il ne dit plus rien de vrai.
  if (error === NO_CONFIRMED_KEY && digest.hasKey) {
    return { text: "Une clé est confirmée\u00a0: «\u00a0Actualiser\u00a0» relance la synthèse.", error: false };
  }
  if (error === NO_MODEL) {
    return { text: "Un modèle est choisi\u00a0: «\u00a0Actualiser\u00a0» relance la synthèse.", error: false };
  }
  if (error === DIGEST_STOPPED) {
    return { text: "La dernière synthèse a été arrêtée\u00a0: ses réglages, sa clé ou ses canaux ont changé.", error: false };
  }
  if (error !== null) return { text: `La dernière synthèse a échoué\u00a0: ${clip(error, ERROR_MAX)}`, error: true };
  const last = digest.lastRun;
  if (!last) return { text: "Aucune vérification pour l’instant.", error: false };
  return { text: `Dernière vérification ${when(last.ts, now)}${last.found ? "" : ", rien à signaler"}.`, error: false };
}
