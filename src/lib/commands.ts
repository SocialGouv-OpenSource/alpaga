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
