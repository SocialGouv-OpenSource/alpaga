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
  if (!id.includes(":")) return null;
  if (id.startsWith("@")) return { kind: "user", id };
  if (id.startsWith("!") || id.startsWith("#")) return eventId ? { kind: "room", id, eventId } : { kind: "room", id };
  return null;
}

/** Canal désigné par un lien : le salon (par son identifiant ou son adresse), ou le message direct avec la personne. */
export function isPermalinkTo(c: Channel, { kind, id }: Permalink): boolean {
  return kind === "room" ? c.id === id || c.aliases.includes(id) : c.kind === "dm" && c.peer === id;
}

/** Lien de partage d’un canal : celui de Tchap pour un salon Tchap, comme son bouton « Copier le lien ». */
export function roomPermalink(roomId: string): string {
  const server = roomId.slice(roomId.indexOf(":") + 1);
  const base = /(^|\.)tchap\.gouv\.fr$/.test(server) ? "https://tchap.gouv.fr/#/room/" : "https://matrix.to/#/";
  return `${base}${roomId}?via=${encodeURIComponent(server)}`;
}

/** Lien d’un message, sur le même modèle : Tchap web l’ouvre sur le message, comme Element. */
export function messagePermalink(roomId: string, eventId: string): string {
  const link = roomPermalink(roomId);
  const query = link.indexOf("?");
  return `${link.slice(0, query)}/${eventId}${link.slice(query)}`;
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
