// Services de La Suite numérique (Visio, Docs…) : leurs liens, reconnus dans
// les messages et les épinglés, et le menu qui les ouvre dans le navigateur.
// Rien n’est demandé à ces services : l’adresse suffit à les reconnaître.

import { trimEndOf } from "./format";

export type ServiceId = "visio" | "docs" | "grist" | "fichiers" | "transfert";

export interface SuiteService {
  id: ServiceId;
  name: string;
  /** Ce qu’on y fait (menu La Suite). */
  description: string;
  host: string;
  /** Intitulé d’un lien vers ce service, quand le message n’en donne pas. */
  item: string;
  /** Bouton qui ouvre le lien. */
  action: string;
}

export const SUITE: SuiteService[] = [
  {
    id: "visio",
    name: "Visio",
    description: "Réunions en visioconférence",
    host: "visio.numerique.gouv.fr",
    item: "Réunion Visio",
    action: "Rejoindre",
  },
  {
    id: "docs",
    name: "Docs",
    description: "Écrire à plusieurs",
    host: "docs.numerique.gouv.fr",
    item: "Document Docs",
    action: "Ouvrir",
  },
  {
    id: "grist",
    name: "Grist",
    description: "Tableaux et bases de données",
    host: "grist.numerique.gouv.fr",
    item: "Document Grist",
    action: "Ouvrir",
  },
  {
    id: "fichiers",
    name: "Fichiers",
    description: "Stocker et partager des fichiers",
    host: "fichiers.numerique.gouv.fr",
    item: "Partage Fichiers",
    action: "Ouvrir",
  },
  {
    id: "transfert",
    name: "France Transfert",
    description: "Envoyer des fichiers volumineux",
    host: "francetransfert.numerique.gouv.fr",
    item: "Envoi France Transfert",
    action: "Ouvrir",
  },
];

export const SUITE_HOME = "https://lasuite.numerique.gouv.fr/";
export const serviceHome = (service: SuiteService) => `https://${service.host}/`;
export const VISIO_HOME = "https://visio.numerique.gouv.fr/";

/** Code d’une salle Visio : trois lettres, quatre, trois (`abc-defg-hij`), tirets facultatifs comme dans Visio. */
const VISIO_CODE = /^[a-z0-9]{3}-?[a-z0-9]{4}-?[a-z0-9]{3}$/i;

/** Code tel que Visio l’écrit : en minuscules, avec ses tirets (`abc-defg-hij`). */
function visioRoom(code: string): string {
  const flat = code.replace(/-/g, "").toLowerCase();
  return `${flat.slice(0, 3)}-${flat.slice(3, 7)}-${flat.slice(7)}`;
}

/** Les lettres d’un code de salle tiré par Alpaga. */
const ROOM_LETTERS = "abcdefghijklmnopqrstuvwxyz";
/** Au-delà, un octet est rejeté : 234 = 26 × 9, pour que chaque lettre ait la même chance. */
const UNBIASED = 234;

/**
 * Code d’une nouvelle salle Visio (#840), comme ceux de Visio : trois lettres, quatre, trois.
 * Aucune API : la salle naît quand une personne connectée par ProConnect ouvre son lien.
 *
 * Le lien vaut clé d’accès à la salle : le tirage vient du générateur cryptographique du
 * système (`crypto.getRandomValues`), jamais de `Math.random`, et sans biais. Dix lettres :
 * 26¹⁰ codes, soit environ 47 bits, la limite du format de Visio.
 */
export function newVisioRoom(random: (count: number) => ArrayLike<number> = systemRandom): string {
  let letters = "";
  while (letters.length < 10) {
    for (const byte of Array.from(random(16))) {
      if (byte < UNBIASED && letters.length < 10) letters += ROOM_LETTERS[byte % ROOM_LETTERS.length];
    }
  }
  return visioRoom(letters);
}

/** `count` octets du générateur cryptographique du système. */
const systemRandom = (count: number) => crypto.getRandomValues(new Uint8Array(count));

/** Lien d’une nouvelle salle Visio, tirée au hasard (`newVisioRoom`). */
export const newVisioUrl = () => `${VISIO_HOME}${newVisioRoom()}`;

export interface SuiteLink {
  service: SuiteService;
  href: string;
  /** Code de la salle, pour une réunion Visio. */
  room: string | null;
}

/** Lien vers une salle, un document… d’un service de La Suite ; rien pour sa page d’accueil ou un autre site. */
export function suiteLink(href: string): SuiteLink | null {
  let url: URL;
  try {
    url = new URL(href);
  } catch {
    return null;
  }
  if (url.protocol !== "https:") return null;
  const service = SUITE.find((s) => s.host === url.hostname);
  if (!service) return null;
  const path = trimEndOf(url.pathname, /\//);
  if (service.id === "visio") {
    const code = path.slice(1);
    return VISIO_CODE.test(code) ? { service, href, room: visioRoom(code) } : null;
  }
  if (service.id === "docs") return /^\/docs\/[^/]+$/.test(path) ? { service, href, room: null } : null;
  return path || url.search ? { service, href, room: null } : null;
}

/** Adresse web saisie, avec ou sans `https://` ; rien si ce n’en est pas une. */
export function webUrl(input: string): string | null {
  const text = input.trim();
  if (!text || /\s/.test(text)) return null;
  try {
    const url = new URL(/^https?:\/\//i.test(text) ? text : `https://${text}`);
    return url.hostname.includes(".") ? url.href : null;
  } catch {
    return null;
  }
}

/** Lien d’une salle Visio, à partir de son lien (même sans `https://`) ou de son seul code. */
export function visioUrl(input: string): string | null {
  const text = input.trim();
  if (VISIO_CODE.test(text)) return `${VISIO_HOME}${visioRoom(text)}`;
  const href = webUrl(text.replace(/^http:\/\//i, "https://"));
  const link = href ? suiteLink(href) : null;
  return link?.service.id === "visio" && link.room ? `${VISIO_HOME}${link.room}` : null;
}

/** Nom de site d’un lien (sans `www.`), pour un lien sans intitulé. */
export function siteOf(href: string): string {
  try {
    return new URL(href).hostname.replace(/^www\./, "");
  } catch {
    return href;
  }
}
