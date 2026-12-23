// Synthèse (#1023) : ce que l’assistant d’activation et la fenêtre de réglages tiennent en
// mémoire, et ce qu’ils en tirent pour le moteur. La clé du service n’y figure nulle part : elle
// reste dans son champ, le temps de la fenêtre.

import { BRIEF_MAX, buildBrief, NO_ANSWERS } from "./digest-brief";
import { hasInvisible, hasVisibleText } from "./format";
import type { Channel, DigestAnswers, DigestConfig, DigestEntry, DigestSchedule, DigestState, Engine, Team } from "./types";

/** Les étapes de l’assistant, dans l’ordre. */
export const SETUP_STEPS = [
  "Ce qui sort de l’appareil",
  "Le service",
  "Les canaux",
  "Ce qui compte pour vous",
  "La consigne",
  "Le rythme",
] as const;

/** Ce que l’agent a saisi, sans la clé. */
export interface DigestDraft {
  /** Étape ouverte de l’assistant, à partir de 0. */
  step: number;
  /** L’agent a lu ce qui sort de l’appareil, et l’accepte. */
  consent: boolean;
  baseUrl: string;
  model: string;
  /** `selected` : les canaux cochés (`rooms`) ; `all` : tous, ceux à venir compris. */
  scope: "selected" | "all";
  /** Gardés quand l’agent passe à « tous », pour les retrouver s’il revient. */
  rooms: string[];
  includeDirect: boolean;
  answers: DigestAnswers;
  brief: string;
  /** La consigne a été modifiée à la main : elle ne suit plus les réponses. */
  briefEdited: boolean;
  schedule: DigestSchedule;
}

/** Une synthèse d’essai : pas demandée, en cours, sans rien à signaler, écrite, ou refusée. */
export type DigestTrial =
  | { kind: "idle" }
  | { kind: "running" }
  | { kind: "empty" }
  | { kind: "entry"; entry: DigestEntry }
  | { kind: "error"; text: string };

/** L’assistant (`setup`) ou les réglages (`settings`), avec ce que le moteur a répondu. */
export interface DigestSetup {
  kind: "setup" | "settings";
  /** L’ouverture de la fenêtre qui porte cette saisie : la clé tapée ne survit pas à une autre. */
  opening: number;
  draft: DigestDraft;
  /** Les modèles que le service propose, `null` tant qu’il n’a pas été vérifié à cette adresse. */
  models: string[] | null;
  checking: boolean;
  modelsError: string | null;
  trial: DigestTrial;
  /** « Activer », « Enregistrer » ou « Désactiver et effacer » attend le moteur. */
  saving: boolean;
  /** Le refus du moteur, tel qu’il l’a dit. */
  error: string | null;
  /** Ce que la fenêtre a à dire d’un enregistrement qui n’a pas tout pris. */
  notice: string | null;
  /** Une clé est tapée dans le champ. Le magasin sait qu’elle y est, jamais ce qu’elle vaut. */
  keyTyped: boolean;
  /**
   * Une clé tapée a été effacée parce que l’adresse a changé : tant qu’elle n’est pas retapée,
   * la clé rangée ne la remplace pas, même si l’adresse est revenue à la sienne.
   */
  keyWiped: boolean;
}

/** Le moteur de synthèse côté page : son état, son téléchargement en cours et sa dernière erreur. */
export interface DigestEngine {
  state: Engine | null;
  /** `percent` : `null` tant que le moteur n’a rien annoncé. */
  download: { percent: number | null } | null;
  error: string | null;
}

export const NO_ENGINE: DigestEngine = { state: null, download: null, error: null };

/** Heure proposée pour « une fois par jour ». */
export const DEFAULT_DAILY = "08:00";

/** Pré-cochés dans l’assistant : les canaux d’équipe et les forums, jamais une conversation privée ni un canal sur invitation. */
const preselected = (c: Channel) => !c.invited && (c.kind === "team" || c.kind === "forum");

/** Le brouillon d’un assistant jamais ouvert. */
export function newDraft(channels: Channel[]): DigestDraft {
  return {
    step: 0,
    consent: false,
    baseUrl: "",
    model: "",
    scope: "selected",
    rooms: channels.filter(preselected).map((c) => c.id),
    includeDirect: false,
    answers: NO_ANSWERS,
    brief: buildBrief(NO_ANSWERS),
    briefEdited: false,
    schedule: { kind: "manual" },
  };
}

/** Le brouillon des réglages : ce que le moteur garde. */
export function draftFromConfig(config: DigestConfig): DigestDraft {
  return {
    step: 0,
    consent: true,
    baseUrl: config.service.baseUrl,
    model: config.service.model,
    scope: config.scope.kind,
    rooms: config.scope.kind === "selected" ? config.scope.rooms : [],
    includeDirect: config.scope.kind === "all" && config.scope.includeDirect,
    answers: config.answers,
    brief: config.brief,
    briefEdited: true,
    schedule: config.schedule,
  };
}

/** Les réglages à confier au moteur. `effort` n’a pas de champ : celui qui est rangé est gardé. */
export function draftConfig(draft: DigestDraft, effort: string | null): DigestConfig {
  return {
    service: { baseUrl: draft.baseUrl.trim(), model: draft.model.trim(), effort },
    scope:
      draft.scope === "all" ? { kind: "all", includeDirect: draft.includeDirect } : { kind: "selected", rooms: draft.rooms },
    brief: draft.brief,
    answers: draft.answers,
    schedule: draft.schedule,
    // La bannière n’a pas encore de réglage.
    banner: false,
  };
}

/**
 * Faut-il saisir la clé ? Oui tant qu’aucune n’est rangée, et dès que l’adresse n’est plus celle
 * pour laquelle elle l’a été : le moteur ne l’envoie jamais à une autre adresse. Les adresses
 * se comparent comme le moteur les range : « …/v1/ » et « …/v1 » sont la même.
 */
export const keyRequired = (digest: DigestState, baseUrl: string): boolean =>
  !digest.hasKey || !digest.config || serviceUrl(digest.config.service.baseUrl) !== serviceUrl(baseUrl);

/** L’adresse comme le moteur la range (norme WHATWG, sans barre finale) ; illisible, telle quelle. */
export function serviceUrl(baseUrl: string): string {
  const typed = baseUrl.trim();
  try {
    return new URL(typed).href.replace(/\/+$/, "");
  } catch {
    return typed;
  }
}

/** La clé à envoyer : `null` pour un champ laissé vide, celle qui est rangée sert alors. */
export const keyToSend = (key: string): string | null => key.trim() || null;

/** Dit comme un refus du moteur : la fenêtre le montre à la même place. */
export const KEY_NEEDED = "la clé du service est à saisir pour cette adresse.";

/** Longueur en caractères, comme le moteur la compte : un emoji vaut un, pas deux. */
export const chars = (text: string): number => [...text].length;

/** Les bornes du moteur, en caractères. */
const URL_MAX = 2048;
const MODEL_MAX = 200;
const KEY_MAX = 512;

/** Les canaux cochés que le compte a encore : le moteur refuse un canal quitté. Liste des canaux pas encore reçue, rien n’est retiré. */
export const joinedRooms = (rooms: string[], channels: Channel[]): string[] =>
  channels.length === 0 ? rooms : rooms.filter((id) => channels.some((c) => c.id === id && !c.invited));

/** Ce dont une synthèse d’essai dépend, hors la clé : tout ce que la demande emporte, que le moteur relit et peut refuser. */
export const trialInputs = (draft: DigestDraft): string => JSON.stringify(draftConfig(draft, null));

/** Ce que le moteur refuserait de l’adresse ; `null` : rien. */
function urlBlocker(baseUrl: string): string | null {
  const typed = baseUrl.trim();
  if (!typed) return "Saisissez l’adresse du service.";
  let url: URL;
  try {
    url = new URL(typed);
  } catch {
    return "L’adresse du service est illisible\u00a0: elle doit commencer par https://.";
  }
  if (url.protocol !== "https:") return "L’adresse du service doit commencer par https://.";
  // Un «\u00a0?\u00a0» ou un «\u00a0#\u00a0» nu ne laisse ni requête ni fragment à lire : le moteur le refuse quand même.
  if (url.username || url.password || typed.includes("?") || typed.includes("#")) {
    return "L’adresse du service ne doit contenir ni identifiant, ni requête (après «\u00a0?\u00a0»), ni fragment (après «\u00a0#\u00a0»).";
  }
  if (chars(serviceUrl(typed)) > URL_MAX) return `L’adresse du service dépasse ${URL_MAX} caractères.`;
  return null;
}

/**
 * Ce qui manque à la clé pour partir ; `null` : rien. `where` : où la saisir, dit quand le champ
 * n’est pas à l’écran (les étapes de l’assistant qui suivent celle du service).
 */
export function keyBlocker(key: string, digest: DigestState, baseUrl: string, where = "", wiped = false): string | null {
  const secret = keyToSend(key);
  if (secret === null) return wiped || keyRequired(digest, baseUrl) ? `Saisissez la clé du service${where}.` : null;
  if (chars(secret) > KEY_MAX) return `La clé du service dépasse ${KEY_MAX} caractères.`;
  if (hasInvisible(secret)) return "La clé du service contient une espace ou un caractère invisible.";
  return null;
}

function modelBlocker(model: string): string | null {
  const name = model.trim();
  if (!name) return "Choisissez ou saisissez un modèle.";
  if (chars(name) > MODEL_MAX) return `Le nom du modèle dépasse ${MODEL_MAX} caractères.`;
  if (hasInvisible(name)) return "Le nom du modèle contient une espace ou un caractère invisible.";
  return null;
}

/** Ce qui manque au service : l’adresse, la clé, puis le modèle. */
export const serviceBlocker = (draft: DigestDraft, key: string, digest: DigestState, wiped = false): string | null =>
  urlBlocker(draft.baseUrl) ?? keyBlocker(key, digest, draft.baseUrl, "", wiped) ?? modelBlocker(draft.model);

export const scopeBlocker = (draft: DigestDraft): string | null =>
  draft.scope === "selected" && draft.rooms.length === 0 ? "Cochez au moins un canal." : null;

export function briefBlocker(draft: DigestDraft): string | null {
  if (!hasVisibleText(draft.brief)) return "Écrivez la consigne, ou reconstruisez-la depuis vos réponses.";
  if (chars(draft.brief) > BRIEF_MAX) return `La consigne dépasse ${BRIEF_MAX} caractères.`;
  return null;
}

/** L’heure de « une fois par jour », telle que le moteur l’accepte : HH:MM, de 00:00 à 23:59. */
export const scheduleBlocker = (draft: DigestDraft): string | null =>
  draft.schedule.kind === "daily" && !/^([01]\d|2[0-3]):[0-5]\d$/.test(draft.schedule.at)
    ? "Choisissez l’heure de la synthèse."
    : null;

const NO_SUPPORT = "Ce système n’a pas de moteur de synthèse\u00a0: la Synthèse ne peut pas y être activée.";
const NOT_INSTALLED =
  "Le moteur de synthèse n’est pas encore téléchargé\u00a0: lancez ou attendez son téléchargement, à l’étape 2.";

/**
 * Ce qui empêche de quitter cette étape de l’assistant, ou d’activer à la dernière ; `null` : rien.
 * `wiped` : une clé tapée a été effacée par un changement d’adresse, elle est à retaper.
 */
export function stepBlocker(
  step: number,
  draft: DigestDraft,
  key: string,
  digest: DigestState,
  engine: DigestEngine,
  wiped = false,
): string | null {
  if (step === 0) return draft.consent ? null : "Cochez la case pour continuer.";
  if (step === 1) return engine.state && !engine.state.supported ? NO_SUPPORT : serviceBlocker(draft, key, digest, wiped);
  if (step === 2) return scopeBlocker(draft);
  if (step === 4) return briefBlocker(draft);
  if (step === 5) {
    // L’assistant rouvert plus loin que le service n’a plus la clé : elle se saisit à l’étape 2.
    const missing = scheduleBlocker(draft) ?? keyBlocker(key, digest, draft.baseUrl, ", à l’étape 2", wiped);
    return missing ?? (engine.state?.installed ? null : NOT_INSTALLED);
  }
  return null;
}

/**
 * Le brouillon a-t-il quitté ce que le moteur garde ? Les réglages le disent avant de fermer.
 * Un canal quitté, sorti du brouillon à l’ouverture, n’est pas un changement de l’agent.
 */
export function draftChanged(draft: DigestDraft, config: DigestConfig, channels: Channel[]): boolean {
  const kept = draftFromConfig(config);
  const reference = { ...kept, rooms: joinedRooms(kept.rooms, channels) };
  const { effort } = config.service;
  return JSON.stringify(draftConfig(draft, effort)) !== JSON.stringify(draftConfig(reference, effort));
}

/** Nombre de modèles montrés : la liste vient du service. */
const MODELS_MAX = 200;

/**
 * La liste des modèles reçue du moteur, relue : sans doublon, bornée. Un nom que le moteur
 * refuserait (plus de 200 caractères, une espace, un caractère invisible) est écarté, pas
 * coupé : coupé, il ne nommerait plus un modèle du service.
 */
export function checkedModels(reply: unknown): string[] {
  if (!Array.isArray(reply)) throw new Error("réponse du moteur illisible.");
  const names = reply.filter((name): name is string => typeof name === "string").filter((name) => modelBlocker(name) === null && name === name.trim());
  return [...new Set(names)].slice(0, MODELS_MAX);
}

/** Part téléchargée, de 0 à 100 ; `null` sans taille annoncée. */
export const downloadPercent = (downloaded: number, total: number): number | null =>
  total > 0 ? Math.max(0, Math.min(100, Math.floor((downloaded * 100) / total))) : null;

/** « 96 Mo » : la taille du téléchargement, arrondie. */
export const megabytes = (bytes: number): string => `${Math.max(1, Math.round(bytes / 1_000_000))}\u00a0Mo`;

export interface ChannelGroup {
  id: string;
  label: string;
  channels: Channel[];
}

const collator = new Intl.Collator("fr", { sensitivity: "base", numeric: true });

/**
 * Les canaux que l’agent peut cocher, regroupés comme la barre latérale : une équipe après
 * l’autre, puis les canaux hors équipe, puis les conversations privées. Sans les invitations en
 * attente ; un canal rangé dans deux équipes n’est montré que dans la première.
 */
export function channelGroups(teams: Team[], channels: Channel[]): ChannelGroup[] {
  const joined = channels.filter((c) => !c.invited);
  const direct = (c: Channel) => c.kind === "dm" || c.kind === "group";
  const byName = (a: Channel, b: Channel) => collator.compare(a.name, b.name);
  const placed = new Set<string>();
  const groups: ChannelGroup[] = [];
  for (const team of teams) {
    const own = joined.filter((c) => !direct(c) && !placed.has(c.id) && c.teamIds.includes(team.id)).sort(byName);
    own.forEach((c) => placed.add(c.id));
    groups.push({ id: team.id, label: team.name, channels: own });
  }
  const others = joined.filter((c) => !direct(c) && !placed.has(c.id)).sort(byName);
  groups.push({ id: "autres", label: teams.length ? "Autres canaux" : "Mes canaux", channels: others });
  groups.push({ id: "prives", label: "Conversations privées", channels: joined.filter(direct).sort(byName) });
  return groups.filter((group) => group.channels.length > 0);
}
