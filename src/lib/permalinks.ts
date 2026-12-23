// Liens vers une conversation ou une personne Tchap : ceux du client web
// (https://tchap.gouv.fr/#/room/…, signature mail) et ceux de matrix.to.

import type { Channel } from "./types";

export interface Permalink {
  kind: "room" | "user";
  /** Identifiant (`!…`, `@…`) ou adresse (`#…`) Matrix. */
  id: string;
  /** Lien vers un message du salon (`…/!salon/$message`) : son identifiant (#614). */
  eventId?: string;
}

// Une adresse de salon commence par `#`, même dans le fragment du lien. Un message suit le
// salon : `/$identifiant`.
const PERMALINK =
  /^https:\/\/(?:matrix\.to\/#|(?:www\.)?tchap\.gouv\.fr\/#\/(?:room|user))\/((?:#|%23)?[^/?#]+)(?:\/((?:\$|%24)[^/?#]+))?/i;

export function parsePermalink(href: string): Permalink | null {
  const match = PERMALINK.exec(href.trim());
  if (!match) return null;
  let id: string;
  let eventId: string | undefined;
  try {
    id = decodeURIComponent(match[1]);
    eventId = match[2] ? decodeURIComponent(match[2]) : undefined;
  } catch {
    return null;
  }
  // Un salon de version 12 n’a plus de serveur dans son identifiant (#850) : `!` et une empreinte.
  // Une personne et une adresse de salon en ont toujours un.
  if (id.startsWith("!") ? id.length < 2 : !id.includes(":")) return null;
  if (id.startsWith("@")) return { kind: "user", id };
  if (id.startsWith("!") || id.startsWith("#")) return eventId ? { kind: "room", id, eventId } : { kind: "room", id };
  return null;
}

/** Canal désigné par un lien : le salon (par son identifiant ou son adresse), ou le message direct avec la personne. */
export function isPermalinkTo(c: Channel, { kind, id }: Permalink): boolean {
  return kind === "room" ? c.id === id || c.aliases.includes(id) : c.kind === "dm" && c.peer === id;
}

/** Le serveur d’un identifiant ou d’une adresse Matrix, ou null : un salon de version 12 n’en a pas (#850). */
const serverOf = (id: string): string | null => (id.includes(":") ? id.slice(id.indexOf(":") + 1) : null);

const TCHAP_WEB_ROOM = "https://tchap.gouv.fr/#/room/";

/** Au plus trois serveurs dans un lien, comme Element. */
const MAX_VIA = 3;

/**
 * Les serveurs par lesquels rejoindre un canal : celui de son adresse, puis ceux de membres
 * certains, le compte ouvert (`me`) et l’autre personne d’une conversation à deux.
 */
export function roomServers(c: Channel | undefined, me: string | null): string[] {
  const ids = [c?.aliases[0], me, c?.peer];
  return [...new Set(ids.flatMap((id) => (id && serverOf(id)) || []))];
}

/** Les serveurs que donne un lien : ses paramètres `via`. */
export function permalinkServers(href: string): string[] {
  const query = href.indexOf("?");
  return query < 0 ? [] : new URLSearchParams(href.slice(query + 1)).getAll("via").filter(Boolean);
}

/**
 * Le début d’un lien vers un salon et ses serveurs (`via`). L’identifiant donne le serveur quand
 * il en porte un ; sinon (version 12), ce sont `servers`.
 */
function roomLink(roomId: string, servers: string[]) {
  const own = serverOf(roomId);
  const via = own ? [own] : servers.slice(0, MAX_VIA);
  const tchap = via.some((server) => /(^|\.)tchap\.gouv\.fr$/.test(server));
  return {
    link: `${tchap ? TCHAP_WEB_ROOM : "https://matrix.to/#/"}${roomId}`,
    query: via.length ? `?${via.map((server) => `via=${encodeURIComponent(server)}`).join("&")}` : "",
  };
}

/** Le salon ouvert dans Tchap web, pour qui en est déjà membre : pas besoin de serveurs (#1160). */
export const tchapWebRoom = (roomId: string): string => `${TCHAP_WEB_ROOM}${roomId}`;

/** Lien de partage d’un canal : celui de Tchap pour un salon Tchap, comme son bouton « Copier le lien ». */
export function roomPermalink(roomId: string, servers: string[] = []): string {
  const { link, query } = roomLink(roomId, servers);
  return link + query;
}

/** Lien d’un message, sur le même modèle : Tchap web l’ouvre sur le message, comme Element. */
export function messagePermalink(roomId: string, eventId: string, servers: string[] = []): string {
  const { link, query } = roomLink(roomId, servers);
  return `${link}/${eventId}${query}`;
}

/** Compte du serveur des externes de Tchap (même règle que le client web, `isExternalHomeserver`). */
export function isExternalUser(userId: string): boolean {
  const server = userId.slice(userId.indexOf(":") + 1);
  return server.split(".").some((label) => ["externe", "ext01", "e"].includes(label.toLowerCase()));
}

/**
 * Nom lisible tiré d’un identifiant Tchap, comme le fait le moteur :
 * `@jeanne.dupont-social.gouv.fr:…` donne « Jeanne Dupont ».
 */
export function nameFromId(userId: string): string {
  const local = userId.replace(/^@/, "").split(":")[0];
  const cut = local.lastIndexOf("-");
  const person = cut > 0 && local.slice(cut + 1).includes(".") ? local.slice(0, cut) : null;
  if (!person) return local;
  const capitalize = (word: string) => word.charAt(0).toLocaleUpperCase("fr") + word.slice(1);
  return person
    .split(".")
    .filter(Boolean)
    .map((word) => word.split("-").map(capitalize).join("-"))
    .join(" ");
}
