// Synthèse (#1023) : la consigne de filtre et de synthèse, assemblée des réponses de l’assistant.
// Un assemblage fixe : les mêmes réponses donnent le même texte, que l’agent peut ensuite modifier.

import { clip } from "./digest";
import { hasVisibleText } from "./format";
import type { DigestAnswers } from "./types";

/** Longueur que le moteur accepte pour une consigne. */
export const BRIEF_MAX = 8000;

/** Longueur gardée d’un texte libre : les trois, avec toutes les cases cochées, tiennent dans `BRIEF_MAX`. */
const FREE_MAX = 2000;

export interface BriefChoice {
  /** Ce que les réponses gardent : il ne change pas quand le libellé change. */
  id: string;
  /** Ce que l’agent lit à côté de la case. */
  label: string;
  /** Ce que la consigne en dit au modèle. */
  line: string;
}

/** Ce qui compte, dans l’ordre de l’assistant et de la consigne. */
export const MATTERS: BriefChoice[] = [
  { id: "requests", label: "Les demandes qui me sont adressées", line: "les demandes qui me sont adressées" },
  { id: "decisions", label: "Les décisions", line: "les décisions prises ou à prendre" },
  { id: "deadlines", label: "Les échéances", line: "les échéances et les dates à tenir" },
  { id: "incidents", label: "Les incidents", line: "les incidents et les pannes" },
  { id: "announcements", label: "Les annonces officielles", line: "les annonces officielles" },
  { id: "unanswered", label: "Les questions restées sans réponse", line: "les questions restées sans réponse" },
];

/** Ce qui ne compte pas. */
export const IGNORED: BriefChoice[] = [
  { id: "chatter", label: "Le bavardage", line: "le bavardage et les échanges de politesse" },
  { id: "automated", label: "Les messages automatiques", line: "les messages automatiques (robots, notifications d’outils)" },
  { id: "closed", label: "Les sujets déjà clos", line: "les sujets déjà clos" },
];

export const LENGTHS: BriefChoice[] = [
  { id: "short", label: "Brève", line: "brève, une ou deux phrases par point" },
  { id: "detailed", label: "Détaillée", line: "détaillée, avec le contexte utile à chaque point" },
];

export const GROUPINGS: BriefChoice[] = [
  { id: "priority", label: "Par priorité", line: "par priorité, ce qui demande une action de ma part en premier" },
  { id: "channel", label: "Par canal", line: "par canal" },
];

/** Les réponses d’un assistant jamais rempli : rien de coché d’office, la forme la plus courte. */
export const NO_ANSWERS: DigestAnswers = {
  role: "",
  matters: [],
  mattersMore: "",
  ignore: [],
  ignoreMore: "",
  length: "short",
  grouping: "priority",
};

/** Un texte libre sur une ligne, borné : il ne casse pas les sections et ne prend pas toute la place. */
const free = (text: string): string => {
  const line = text.replace(/[\s\u0085]+/g, " ").trim().replace(/^#+(?= |$)/, "").trim();
  return hasVisibleText(line) ? clip(line, FREE_MAX - 1) : "";
};

/** Les lignes d’une section : les cases cochées dans l’ordre de `choices`, puis le texte libre. */
function lines(choices: BriefChoice[], picked: string[], more: string, none: string): string {
  const list = choices.filter((choice) => picked.includes(choice.id)).map((choice) => choice.line);
  const extra = free(more);
  if (extra) list.push(extra);
  return list.length ? list.map((line) => `- ${line}`).join("\n") : none;
}

/** La valeur choisie, ou la première quand la réponse n’en est pas une. */
const pick = (choices: BriefChoice[], id: string): string => (choices.find((c) => c.id === id) ?? choices[0]).line;

/**
 * La consigne que donnent ces réponses : quatre sections, toujours dans le même ordre. Les cases
 * suivent l’ordre de l’assistant, pas celui où elles ont été cochées ; un identifiant inconnu
 * est laissé. Elle ne dépasse jamais `BRIEF_MAX`.
 */
export function buildBrief(answers: DigestAnswers): string {
  const role = free(answers.role);
  return [
    "## Qui je suis",
    role || "Je n’ai rien précisé de mon rôle ni de mes sujets.",
    "",
    "## Ce qui compte pour moi",
    lines(MATTERS, answers.matters, answers.mattersMore, "Rien de particulier\u00a0: signale ce qui te semble important."),
    "",
    "## Ce qui ne compte pas",
    lines(IGNORED, answers.ignore, answers.ignoreMore, "Rien de particulier."),
    "",
    "## Forme",
    `- Longueur\u00a0: ${pick(LENGTHS, answers.length)}.`,
    `- Regroupement\u00a0: ${pick(GROUPINGS, answers.grouping)}.`,
  ].join("\n");
}
