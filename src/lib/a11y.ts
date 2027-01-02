// Textes pour les lecteurs d’écran : ce que les pastilles, les icônes et les
// messages qui arrivent disent à l’œil (RGAA 1.1, 7.5 et 11).

import { attachmentName } from "./attachments";
import { plainPreview, plural } from "./format";
import type { Channel, Message } from "./types";
import { everyMessageCounts, mentionCount } from "./unread";

/**
 * Nom d’une rangée de canal : son nom, puis ce que montrent l’icône (sur
 * invitation, forum public), l’étiquette EXT et la pastille. Même ordre que
 * pour les équipes du rail : « équipe-produit, 2 mentions », « annonces, 3 non lus ».
 * Une conversation privée dit ses messages non lus, que compte sa pastille rouge (#491) :
 * « Marie Lefèvre, 3 non lus ». Seulement marquée non lue, elle n'annonce pas de message :
 * « Marie Lefèvre, non lu », comme son point.
 * `call` : personnes dans l’appel de groupe en cours, là où la rangée le montre (#1160).
 * `replies` : la rangée porte le point des réponses de fil (#1740).
 */
export function channelRowLabel(
  c: Channel,
  external: boolean | null,
  draft = false,
  call = 0,
  replies = false,
): string {
  const parts = [c.name];
  if (c.kind === "invite") parts.push("sur invitation");
  else if (c.kind === "forum") parts.push("forum public");
  if (external) parts.push("externes autorisés");
  // Un message commencé et pas envoyé (#652).
  if (draft) parts.push("brouillon");
  if (c.notify === "mute") parts.push("notifications coupées");
  // Avant la pastille, et même en sourdine : un appel n’est pas un message non lu.
  if (call > 0) parts.push("appel de groupe en cours", callCount(call));
  if (c.invited) parts.push("invitation à rejoindre");
  // Dans une conversation privée, où chaque message compte comme une mention, la pastille
  // rouge compte les messages non lus (#491).
  else if (everyMessageCounts(c) && mentionCount(c) > 0) parts.push(plural(mentionCount(c), "non lu", "non lus"));
  else if (c.mentions > 0) parts.push(plural(c.mentions, "mention", "mentions"));
  // En sourdine (#391) : la rangée ne dit ni nombre ni « non lu », comme elle ne les montre pas.
  else if (c.notify === "mute") return parts.join(", ");
  else if (c.unreadCount) parts.push(plural(c.unreadCount, "non lu", "non lus"));
  else if (c.unread) parts.push("non lu");
  else if (replies) parts.push("nouvelles réponses dans un fil");
  return parts.join(", ");
}

/** Personnes dans un appel de groupe : « 3 participants » (#1160). */
export const callCount = (participants: number) => plural(participants, "participant", "participants");

/**
 * Appel de groupe en cours, à l’ouverture de son canal ou quand il y commence (#1160) :
 * « Appel de groupe en cours dans #migration-tchap, 3 participants ».
 */
export function callText(c: Channel, participants: number): string {
  return ["Appel de groupe en cours", arrivalPlace(c, false)].filter(Boolean).join(" ") + `, ${callCount(participants)}`;
}

/** Titre de la fenêtre (RGAA 8.6) : l’écran affiché, puis l’app. « #général – Alpaga ». */
export const pageTitle = (screen?: string) => (screen ? `${screen} – Alpaga` : "Alpaga");

/** Écran sans session : son titre, celui de son h1. */
export function sessionScreen(kind: string): string | undefined {
  if (kind === "loggedOut") return "Connexion";
  if (kind === "loggingIn") return "Connexion en cours";
  if (kind === "needsRecovery") return "Vérifiez cette session";
  if (kind === "rescue") return "Alpaga ne s’est pas ouvert normalement";
  return undefined;
}

/** Une équipe du rail : « Projet Atlas, non lu », « Direction du numérique, 3 mentions ». */
export function teamRowLabel(name: string, mentions: number, unread: boolean): string {
  if (mentions > 0) return `${name}, ${plural(mentions, "mention", "mentions")}`;
  return unread ? `${name}, non lu` : name;
}

// ------------------------------------------------- messages qui arrivent

/** Ce que l’annonce retient d’un fil de messages pour reconnaître les nouveaux. */
export interface Seen {
  key: string;
  ids: Set<string>;
  lastId: string | null;
  /** Heure de la première lecture du fil : rien d’antérieur n’est annoncé. */
  since: number;
}

/** Messages déjà là quand le fil s’affiche : ils ne seront pas annoncés. */
export function firstLook(key: string, items: Message[], now: number): Seen {
  return { key, ids: new Set(items.map((m) => m.id)), lastId: lastId(items), since: now };
}

const lastId = (items: Message[]) => (items.length ? items[items.length - 1].id : null);

/** Marge pour l’horloge du serveur : un message envoyé juste avant l’ouverture arrive encore. */
const CLOCK_MARGIN = 30_000;

const SILENT: ReadonlySet<Message["kind"]> = new Set(["membership", "redacted", "other"]);

/**
 * Messages arrivés depuis la dernière lecture : ceux qui suivent le dernier
 * message connu. L’historique chargé plus haut, les vôtres, les arrivées et
 * départs, et le rattrapage d’une conversation déjà ancienne ne comptent pas.
 * Met `seen` à jour.
 */
export function arrivals(seen: Seen, items: Message[]): Message[] {
  let from = 0;
  if (seen.lastId !== null) {
    from = items.length;
    while (from > 0 && items[from - 1].id !== seen.lastId) from--;
  }
  // Dernier message connu disparu : le fil a été rechargé, rien à annoncer.
  const fresh =
    from === 0 && seen.lastId !== null
      ? []
      : items
          .slice(from)
          .filter((m) => !seen.ids.has(m.id) && !m.own && !SILENT.has(m.kind) && m.ts >= seen.since - CLOCK_MARGIN);
  items.forEach((m) => seen.ids.add(m.id));
  seen.lastId = lastId(items) ?? seen.lastId;
  return fresh;
}

const PREVIEW = 140;

function preview(body: string): string {
  const text = plainPreview(body).replace(/\s+/g, " ").trim();
  if (text.length <= PREVIEW) return text;
  const cut = text.slice(0, PREVIEW);
  return `${cut.slice(0, Math.max(cut.lastIndexOf(" "), PREVIEW - 20))}…`;
}

/**
 * Où arrive le message, dans la phrase lue : « dans #migration-tchap »,
 * « dans le fil », rien pour un message direct (la personne suffit).
 */
export function arrivalPlace(c: Channel, thread: boolean): string {
  if (thread) return "dans le fil";
  if (c.kind === "dm") return "";
  if (c.kind === "group") return "dans le groupe";
  return `dans #${c.name}`;
}

/** Une phrase par message : auteur, lieu, début du texte. */
export function arrivalText(m: Message, place: string): string {
  const who = m.senderName || m.sender;
  const where = place ? ` ${place}` : "";
  const intro = m.highlighted ? `${who} vous mentionne${where}` : `${who}${where}`;
  switch (m.kind) {
    case "image":
      return `${intro} : une image`;
    case "video":
      return `${intro} : une vidéo`;
    case "audio":
      return `${intro} : un message audio`;
    case "file":
      return `${intro} : fichier ${attachmentName(m.attachment?.name ?? m.body)}`;
    case "utd":
      return `${intro} : message chiffré, illisible pour l’instant`;
    case "poll":
      return `${intro} : sondage, ${preview(m.body)}`;
    case "emote":
      return `${who} ${preview(m.body)}${where ? ` (${place})` : ""}`;
    default:
      return `${intro} : ${preview(m.body)}`;
  }
}

/** Au-delà de ce nombre, une seule phrase : « 5 nouveaux messages dans #canal ». */
export const ANNOUNCE_EACH = 3;

export function arrivalsText(messages: Message[], place: string): string[] {
  if (messages.length > ANNOUNCE_EACH) {
    const count = plural(messages.length, "nouveau message", "nouveaux messages");
    return [place ? `${count} ${place}` : `${count} de ${messages[0].senderName || messages[0].sender}`];
  }
  return messages.map((m) => arrivalText(m, place));
}
