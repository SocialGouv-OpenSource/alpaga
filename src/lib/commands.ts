// Commandes « / » de la zone de saisie (#742), comme dans Mattermost : une liste filtrée
// s'ouvre à la frappe de « / », chaque commande avec son aide d'une ligne. Un texte qui
// commence par une commande inconnue ne part pas : « //texte » envoie « /texte » tel quel.

export interface Command {
  name: string;
  /** Ce qui suit la commande, pour l'aide : « @personne [message] ». */
  args: string;
  help: string;
}

export const COMMANDS: readonly Command[] = [
  { name: "me", args: "action", help: "Écrit une action à la troisième personne, après votre nom" },
  { name: "shrug", args: "[message]", help: "Ajoute ¯\\_(ツ)_/¯ à la fin du message" },
  { name: "msg", args: "@personne [message]", help: "Ouvre la conversation directe avec la personne, et y envoie le message" },
  { name: "join", args: "canal", help: "Rejoint un canal, par son nom dans l’équipe ou par son adresse" },
  { name: "leave", args: "", help: "Quitte ce canal, après confirmation" },
  { name: "mute", args: "", help: "Coupe ou rétablit les notifications de ce canal" },
  { name: "invite", args: "@personne", help: "Invite une personne dans ce canal" },
  { name: "header", args: "description", help: "Change la description de ce canal" },
  { name: "dnd", args: "", help: "Active ou arrête « Ne pas déranger »" },
  { name: "visio", args: "", help: "Pose ici le lien d’une nouvelle salle Visio" },
  { name: "date", args: "[hier | JJ/MM/AAAA]", help: "Va au premier message d’un jour, ou ouvre le choix de la date" },
];

export type Parsed =
  | { kind: "command"; command: Command; arg: string }
  | { kind: "unknown"; name: string }
  | { kind: "text"; text: string };

/**
 * Ce que veut dire le texte envoyé : une commande, une commande inconnue, ou du texte.
 * « /home/moi » ou « / » restent du texte : une commande est un mot suivi d'un blanc ou
 * de la fin. « //me » envoie « /me » tel quel.
 */
export function parseCommand(text: string): Parsed {
  const trimmed = text.trim();
  if (/^\/\/[a-z]/i.test(trimmed)) return { kind: "text", text: trimmed.slice(1) };
  const match = /^\/([a-z]+)(?:\s+([\s\S]*))?$/i.exec(trimmed);
  if (!match) return { kind: "text", text: trimmed };
  const command = COMMANDS.find((c) => c.name === match[1].toLowerCase());
  return command ? { kind: "command", command, arg: (match[2] ?? "").trim() } : { kind: "unknown", name: match[1] };
}

/** Le nom de commande en cours de frappe, sans le « / », si le curseur est dans le premier mot. */
export function commandQuery(value: string, cursor: number): string | null {
  const match = /^\/([a-z]*)$/i.exec(value.slice(0, cursor));
  if (!match || /^\S/.test(value.slice(cursor))) return null;
  return match[1].toLowerCase();
}

/** Les commandes proposées pour ce qui est tapé. */
export const commandOptions = (query: string): Command[] => COMMANDS.filter((c) => c.name.startsWith(query));

/** Texte inséré quand on choisit une commande : son nom, puis un blanc pour la suite. */
export const commandText = (command: Command) => `/${command.name} `;

/** Le haussement d'épaules, en Markdown : les barres et soulignés s'affichent tels quels. */
export const SHRUG = "¯\\\\\\_(ツ)\\_/¯";

/** Message d'une commande inconnue : rien n'est envoyé. */
export const unknownCommand = (name: string) =>
  `Commande inconnue : /${name}. Pour envoyer ce texte tel quel, commencez-le par « // ».`;

/** Minuit, heure de l’ordinateur, du jour de `ts`. */
export function dayStart(ts: number): number {
  const d = new Date(ts);
  d.setHours(0, 0, 0, 0);
  return d.getTime();
}

/**
 * Le jour demandé après /date (#968), à minuit : « aujourd’hui », « hier », ou JJ/MM, avec
 * l’année en 2 ou 4 chiffres si besoin (sans elle, la dernière date passée de ce nom).
 * Null si le texte n’est pas une date, ou si le jour est à venir.
 */
export function parseDay(arg: string, now: number): number | null {
  const text = arg.trim().toLowerCase().replace(/’/g, "'");
  const today = dayStart(now);
  if (text === "aujourd'hui") return today;
  if (text === "hier") return dayStart(today - 12 * 3600_000);
  const match = /^(\d{1,2})[/.-](\d{1,2})(?:[/.-](\d{2}|\d{4}))?$/.exec(text);
  if (!match) return null;
  const [day, month] = [Number(match[1]), Number(match[2]) - 1];
  const thisYear = new Date(now).getFullYear();
  let year = match[3] ? Number(match[3]) : thisYear;
  if (year < 100) year += 2000;
  let date = new Date(year, month, day);
  if (date.getDate() !== day || date.getMonth() !== month) return null;
  // Sans année, un jour encore à venir cette année est celui de l’an dernier.
  if (!match[3] && date.getTime() > today) date = new Date(year - 1, month, day);
  return date.getTime() > today ? null : date.getTime();
}
