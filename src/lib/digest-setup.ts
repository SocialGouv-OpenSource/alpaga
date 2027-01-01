// Synthèse (#1023) : ce que l’assistant d’activation et la fenêtre de réglages tiennent en
// mémoire, et ce qu’ils en tirent pour le moteur. La clé du service n’y figure nulle part : elle
// se saisit dans la fenêtre de confirmation, que le moteur ouvre, et ne passe jamais par la page.

import { BRIEF_MAX, buildBrief, NO_ANSWERS } from "./digest-brief";
import { fold, hasInvisible, hasVisibleText, plural } from "./format";
import type {
  Channel,
  DigestAnswers,
  DigestConfig,
  DigestConfigSent,
  DigestEntry,
  DigestExclusion,
  DigestModel,
  DigestModels,
  DigestSchedule,
  DigestState,
  Engine,
  Team,
} from "./types";

/** Les étapes de l’assistant, dans l’ordre. */
export const SETUP_STEPS = [
  "Ce qui sort de l’appareil",
  "Le service",
  "Les canaux",
  "Ce qui compte pour vous",
  "La consigne",
  "Le rythme",
] as const;

/** Ce que l’agent a saisi. La clé n’en fait jamais partie. */
export interface DigestDraft {
  /** Étape ouverte de l’assistant, à partir de 0. */
  step: number;
  /** L’agent a lu ce qui sort de l’appareil, et l’accepte. */
  consent: boolean;
  baseUrl: string;
  /**
   * `null` : pas touché ici (#1670). C’est alors celui des réglages rangés pour cette adresse,
   * ou celui que le moteur choisira à la confirmation de la clé (`draftModel`).
   */
  model: string | null;
  /**
   * `selected` : les canaux cochés (`rooms`) ; `all` : tous ceux que la synthèse peut lire. Au
   * passage, le moteur range ceux que la fenêtre a montrés (`allRooms`) ; un canal rejoint ensuite
   * attend d’être ajouté ou écarté.
   */
  scope: "selected" | "all";
  /** Gardés quand l’agent passe à « tous », pour les retrouver s’il revient. */
  rooms: string[];
  /**
   * « Tous » au passage : les canaux que la fenêtre montre, tenus à jour tant qu’elle les montre
   * (l’étape « Les canaux », les réglages), figés ensuite. Le moteur range ceux-là, pas ceux qu’il
   * admet au clic sur « Activer ».
   */
  allRooms: string[];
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
  /** L’ouverture de la fenêtre qui porte cette saisie : une réponse tardive n’agit pas sur une autre. */
  opening: number;
  draft: DigestDraft;
  /** Ce que le service propose, `null` tant qu’il n’a pas été vérifié à cette adresse. */
  models: DigestModels | null;
  checking: boolean;
  modelsError: string | null;
  trial: DigestTrial;
  /** « Activer », « Enregistrer » ou « Désactiver et effacer » attend le moteur. */
  saving: boolean;
  /** Le refus du moteur à « Activer » ou à « Enregistrer », tel qu’il l’a dit. */
  error: string | null;
  /** Le refus du moteur à « Désactiver et effacer », tel qu’il l’a dit : l’assistant ne le montre pas. */
  eraseError: string | null;
  /** Ce que la fenêtre a à dire d’un enregistrement qui n’a pas tout pris. */
  notice: string | null;
  /** « Saisir la clé… » attend le moteur, qui ouvre la fenêtre de confirmation. */
  requesting: boolean;
  /** Le refus du moteur à « Saisir la clé… », tel qu’il l’a dit. */
  requestError: string | null;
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

/** Les canaux que la synthèse peut lire, d’après le moteur : lui seul en juge (`joinedRooms`). */
export const admittedRooms = (digest: DigestState): Set<string> =>
  new Set(digest.joinedRooms.filter((room) => room.exclusion === null).map((room) => room.roomId));

/**
 * Les canaux cochés que la synthèse peut encore lire : le moteur refuserait les autres. Dans les
 * réglages (`settings`), un canal rangé dont la règle d’accès n’est pas encore connue reste : ce
 * n’est que passager, la fenêtre le liste avec sa raison, et le moteur dit « Réessayez dans un
 * instant » plutôt que de le perdre en silence.
 */
export const keptRooms = (rooms: string[], digest: DigestState, settings = false): string[] => {
  const admitted = admittedRooms(digest);
  const unknown = new Set(
    settings ? digest.excludedRooms.filter((room) => room.reason === "unknownRule").map((room) => room.roomId) : [],
  );
  return rooms.filter((id) => admitted.has(id) || unknown.has(id));
};

/** Les canaux proposés : ceux de la barre latérale que la synthèse peut lire. */
export const offeredChannels = (channels: Channel[], digest: DigestState): Channel[] => {
  const admitted = admittedRooms(digest);
  return channels.filter((c) => admitted.has(c.id));
};

/**
 * « Tous » : les canaux que la fenêtre montre, ceux que le moteur rangera au passage. Triés comme
 * il les range : la barre latérale suit la récence, et un message reçu ne change pas la liste.
 */
export const shownRooms = (channels: Channel[], digest: DigestState): string[] =>
  offeredChannels(channels, digest)
    .map((c) => c.id)
    .sort();

/** Pré-cochés dans l’assistant, parmi les canaux admis : les canaux d’équipe et les forums. */
const preselected = (c: Channel) => c.kind === "team" || c.kind === "forum";

/** Le brouillon d’un assistant jamais ouvert. */
export function newDraft(channels: Channel[], digest: DigestState): DigestDraft {
  return {
    step: 0,
    consent: false,
    baseUrl: "",
    model: null,
    scope: "selected",
    rooms: offeredChannels(channels, digest)
      .filter(preselected)
      .map((c) => c.id),
    allRooms: [],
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
    model: null,
    scope: config.scope.kind,
    rooms: config.scope.kind === "selected" ? config.scope.rooms : [],
    allRooms: config.scope.kind === "all" ? config.scope.rooms : [],
    answers: config.answers,
    brief: config.brief,
    briefEdited: true,
    schedule: config.schedule,
  };
}

/**
 * Le modèle du brouillon : celui saisi ; sinon celui des réglages rangés (`kept`), s’ils sont à la
 * même adresse ; sinon rien, et le moteur le choisit à la confirmation de la clé.
 */
export function draftModel(draft: DigestDraft, kept: DigestConfig | null): string {
  if (draft.model !== null) return draft.model.trim();
  return kept && serviceUrl(kept.service.baseUrl) === serviceUrl(draft.baseUrl) ? kept.service.model : "";
}

/**
 * Les réglages à confier au moteur, d’après ceux qu’il garde (`kept`). `effort` n’a pas de champ :
 * celui qui est rangé est gardé. « Tous » déjà rangé repart tel que le moteur l’a rendu ; au
 * passage à « Tous », les canaux que la fenêtre a montrés.
 */
export function draftConfig(draft: DigestDraft, kept: DigestConfig | null): DigestConfigSent {
  return {
    service: { baseUrl: draft.baseUrl.trim(), model: draftModel(draft, kept), effort: kept?.service.effort ?? null },
    scope:
      draft.scope === "all"
        ? kept?.scope.kind === "all"
          ? kept.scope
          : { kind: "all", rooms: draft.allRooms }
        : { kind: "selected", rooms: draft.rooms },
    brief: draft.brief,
    answers: draft.answers,
    schedule: draft.schedule,
    // La bannière n’a pas encore de réglage.
    banner: false,
  };
}

/**
 * L’adresse saisie est-elle celle des réglages rangés ? Les adresses se comparent comme le moteur
 * les range : « …/v1/ » et « …/v1 » sont la même.
 */
export const sameAddress = (digest: DigestState, baseUrl: string): boolean =>
  !!digest.config && serviceUrl(digest.config.service.baseUrl) === serviceUrl(baseUrl);

/**
 * Ce qui empêche de parler au service avec la clé (« Vérifier », « Essayer ») ; `null` : rien.
 * Le moteur n’emploie que la clé confirmée pour l’adresse des réglages : sans elle, ou pour une
 * autre adresse, il refuserait.
 */
export function keyBlocker(digest: DigestState, baseUrl: string): string | null {
  if (!digest.enabled || !digest.config) {
    return "La clé du service se saisit après «\u00a0Activer\u00a0», dans la fenêtre de confirmation qui s’ouvre alors.";
  }
  if (!sameAddress(digest, baseUrl)) {
    return "Cette adresse n’est pas encore enregistrée\u00a0: «\u00a0Enregistrer\u00a0» ouvre la fenêtre où la confirmer et saisir sa clé.";
  }
  if (digest.pendingAddress !== null) return "Confirmez l’adresse et saisissez la clé dans la fenêtre qui s’est ouverte.";
  if (!digest.hasKey) return "Aucune clé n’est confirmée pour cette adresse\u00a0: «\u00a0Saisir la clé…\u00a0» ouvre la fenêtre où la saisir.";
  return null;
}

/** L’adresse comme le moteur la range (norme WHATWG, sans barre finale) ; illisible, telle quelle. */
export function serviceUrl(baseUrl: string): string {
  const typed = baseUrl.trim();
  try {
    return new URL(typed).href.replace(/\/+$/, "");
  } catch {
    return typed;
  }
}

/**
 * Les réglages envoyés et ceux que le moteur a rangés sont-ils les mêmes, tels qu’il les range ?
 * Adresse normalisée, canaux comparés comme des ensembles (« Tous » : `dismissed` vide au
 * passage), tout le reste à l’identique.
 */
export function sameStored(sent: DigestConfigSent, stored: DigestConfig): boolean {
  const scope = (s: DigestConfigSent["scope"]) => ({
    kind: s.kind,
    rooms: [...s.rooms].sort(),
    dismissed: "dismissed" in s ? [...s.dismissed].sort() : [],
  });
  const shape = (c: DigestConfigSent) => ({
    service: { baseUrl: serviceUrl(c.service.baseUrl), model: c.service.model, effort: c.service.effort },
    scope: scope(c.scope),
    brief: c.brief,
    // Champ par champ : l'ordre des clés d'un objet venu du moteur ou de la page ne compte pas.
    answers: [c.answers.role, c.answers.matters, c.answers.mattersMore, c.answers.ignore, c.answers.ignoreMore, c.answers.length, c.answers.grouping],
    schedule: [c.schedule.kind, "hours" in c.schedule ? c.schedule.hours : null, "at" in c.schedule ? c.schedule.at : null],
    banner: c.banner,
  });
  return JSON.stringify(shape(sent)) === JSON.stringify(shape(stored));
}

/** Longueur en caractères, comme le moteur la compte : un emoji vaut un, pas deux. */
export const chars = (text: string): number => [...text].length;

/** Les bornes du moteur, en caractères. */
const URL_MAX = 256;
const MODEL_MAX = 200;

/**
 * Ce dont une synthèse d’essai dépend : tout ce que la demande emporte, que le moteur relit et
 * peut refuser. Le modèle tel que saisi : vidé n’est pas « pas touché ».
 */
export const trialInputs = (draft: DigestDraft): string => JSON.stringify([draftConfig(draft, null), draft.model]);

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

/** Ce que le moteur refuserait d’un nom de modèle, sans blanc autour ; `null` : rien. */
function modelBlocker(name: string): string | null {
  if (!name) return "Choisissez ou saisissez un modèle.";
  if (chars(name) > MODEL_MAX) return `Le nom du modèle dépasse ${MODEL_MAX} caractères.`;
  if (hasInvisible(name)) return "Le nom du modèle contient une espace ou un caractère invisible.";
  return null;
}

/**
 * Ce qui manque au service : l’adresse, puis le modèle. La clé n’en est pas : elle se saisit dans
 * la fenêtre de confirmation, et le moteur choisit alors le modèle qui manque.
 */
export function serviceBlocker(draft: DigestDraft, digest: DigestState): string | null {
  const address = urlBlocker(draft.baseUrl);
  if (address !== null) return address;
  return chosenLater(draft, digest) ? null : modelBlocker(draftModel(draft, digest.config));
}

/**
 * Aucun modèle, et la clé reste à confirmer : le moteur en choisira un à sa confirmation. Un modèle
 * rangé dont la clé est là ne se vide pas, même si une autre clé attend : il sert encore.
 */
export const chosenLater = (draft: DigestDraft, digest: DigestState): boolean =>
  draftModel(draft, digest.config) === "" &&
  keyBlocker(digest, draft.baseUrl) !== null &&
  !(digest.hasKey && sameAddress(digest, draft.baseUrl) && !!digest.config?.service.model);

/** Ce qui empêche une synthèse d’essai : la clé, puis le modèle ; `null` : rien. */
export const trialBlocker = (draft: DigestDraft, digest: DigestState): string | null =>
  keyBlocker(digest, draft.baseUrl) ?? modelBlocker(draftModel(draft, digest.config));

/**
 * Ce que le moteur refuserait des canaux ; `null` : rien. « Tous » au passage sans canal montré
 * ne part pas : une liste vide, le moteur la lirait comme « les canaux admis à l’instant ».
 */
export function scopeBlocker(draft: DigestDraft, kept: DigestConfig | null = null): string | null {
  if (draft.scope === "selected") return draft.rooms.length === 0 ? "Cochez au moins un canal." : null;
  return kept?.scope.kind !== "all" && draft.allRooms.length === 0 ? "Aucun canal ne peut être lu pour l’instant." : null;
}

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

/** Pourquoi la Synthèse ne peut pas être activée ici, d’après le moteur ; `null` : elle le peut. */
export function engineRefusal(engine: Engine | null): string | null {
  if (!engine || engine.supported) return null;
  return engine.refusal
    ? `${engine.refusal} La Synthèse ne peut pas être activée sur ce système.`
    : "Ce système n’a pas de moteur de synthèse (iterion)\u00a0: la Synthèse ne peut pas y être activée.";
}

const NOT_INSTALLED =
  "Le moteur de synthèse (iterion) n’est pas encore téléchargé\u00a0: attendez la fin de son téléchargement, ou relancez-le à l’étape 2.";

/** Ce qui empêche de quitter cette étape de l’assistant, ou d’activer à la dernière ; `null` : rien. */
export function stepBlocker(step: number, draft: DigestDraft, engine: DigestEngine, digest: DigestState): string | null {
  if (step === 0) return draft.consent ? null : "Cochez la case pour continuer.";
  if (step === 1) return engineRefusal(engine.state) ?? serviceBlocker(draft, digest);
  if (step === 2) return scopeBlocker(draft);
  if (step === 4) return briefBlocker(draft);
  if (step === 5) {
    // Un canal quitté depuis l’étape des canaux peut avoir vidé le choix : « Activer » le dit, et où le refaire.
    const scope = scopeBlocker(draft);
    if (scope !== null) return `${scope} Revenez à l’étape 3, «\u00a0Les canaux\u00a0».`;
    // La clé confirmée sans modèle, l’assistant resté ouvert : le modèle manque, et le moteur ne le choisira plus.
    const service = serviceBlocker(draft, digest);
    if (service !== null) return `${service} Revenez à l’étape 2, «\u00a0Le service\u00a0».`;
    return scheduleBlocker(draft) ?? (engine.state?.installed ? null : NOT_INSTALLED);
  }
  return null;
}

/**
 * Le brouillon a-t-il quitté ce que le moteur garde ? Les réglages le disent avant de fermer.
 * Un canal que la synthèse ne lit plus, sorti du brouillon à l’ouverture, n’est pas un
 * changement de l’agent.
 */
export function draftChanged(draft: DigestDraft, config: DigestConfig, digest: DigestState): boolean {
  const kept = draftFromConfig(config);
  const reference = { ...kept, rooms: keptRooms(kept.rooms, digest, true) };
  return JSON.stringify(draftConfig(draft, config)) !== JSON.stringify(draftConfig(reference, config));
}

/** Les raisons de ne pas lire un salon, au singulier et au pluriel, dans l’ordre où l’écran les dit. */
const UNADMITTED: { reason: DigestExclusion; one: string; many: string }[] = [
  { reason: "direct", one: "message direct", many: "messages directs" },
  { reason: "external", one: "salon ouvert aux externes", many: "salons ouverts aux externes" },
  { reason: "unknownRule", one: "salon à la règle d’accès pas encore connue", many: "salons à la règle d’accès pas encore connue" },
  { reason: "space", one: "espace", many: "espaces" },
];

/** Ce que la liste des canaux ne propose pas, et pourquoi, d’après le moteur ; `null` : rien. */
export function unadmittedSummary(digest: DigestState): string | null {
  const parts = UNADMITTED.map(({ reason, one, many }) => {
    const count = digest.joinedRooms.filter((room) => room.exclusion === reason).length;
    return count === 0 ? null : plural(count, one, many);
  }).filter((part): part is string => part !== null);
  return parts.length === 0 ? null : `Non proposés, la synthèse ne les lit pas\u00a0: ${parts.join(", ")}.`;
}

/** Nombre de modèles montrés, comme le moteur les borne : la liste vient du service. */
const MODELS_MAX = 1000;

/**
 * La liste des modèles reçue du moteur, relue : sans doublon, bornée. Un nom que le moteur
 * refuserait (plus de 200 caractères, une espace, un caractère invisible) est écarté, pas
 * coupé : coupé, il ne nommerait plus un modèle du service.
 */
export function checkedModels(reply: unknown): DigestModels {
  const { models, suggested } = (reply ?? {}) as { models?: unknown; suggested?: unknown };
  if (!Array.isArray(models)) throw new Error("réponse du moteur illisible.");
  const usable = (name: unknown): name is string => typeof name === "string" && modelBlocker(name) === null;
  const byId = new Map<string, DigestModel>();
  for (const model of models as Partial<Record<keyof DigestModel, unknown>>[]) {
    const id = model?.id;
    if (!usable(id) || byId.has(id)) continue;
    byId.set(id, { id, tools: typeof model.tools === "boolean" ? model.tools : null });
  }
  return { models: [...byId.values()].slice(0, MODELS_MAX), suggested: usable(suggested) ? suggested : null };
}

/**
 * Les modèles dont le nom porte chaque mot de `query`, dans l’ordre du service. Sans mot, tous :
 * « deepseek pro » trouve « deepseek-v4-pro ».
 */
export function matchingModels(models: DigestModel[], query: string): DigestModel[] {
  const words = fold(query).split(/\s+/).filter(Boolean);
  return models.filter(({ id }) => words.every((word) => fold(id).includes(word)));
}

/** Ce que la fenêtre dit du modèle que le moteur conseille, à côté du bouton qui le choisit. */
export const suggestionText = (model: string): string => `Le modèle DeepSeek le plus récent de ce service\u00a0: ${model}.`;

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
 * Les canaux que l’agent peut cocher (ceux que l’appelant donne : les admis), regroupés comme la
 * barre latérale : une équipe après l’autre, puis les canaux hors équipe, puis les conversations
 * à plusieurs. Sans les invitations en attente ; un canal rangé dans deux équipes n’est montré
 * que dans la première.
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
