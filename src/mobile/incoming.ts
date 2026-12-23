// Partage reçu d’une autre app (#962). Le téléphone en garde une copie, après avoir contrôlé
// d’où elle vient et sa taille : dans le cache de l’app sur Android (`IncomingShares.kt`), dans
// le groupe d’apps sur iPhone (extension `ShareExtension`, puis `incoming.rs`). La page la lit
// par morceaux, une fois le canal choisi, puis la fait effacer. Rien ne part d’ici : les
// fichiers et le texte attendent dans la zone de saisie, et passent à l’envoi par le même
// nettoyage que toute pièce jointe. Tout ce qui arrive vient d’une autre app : le nom, le
// type et le texte sont repris à zéro.

import { invoke } from "@tauri-apps/api/core";
import { useEffect, useRef, useSyncExternalStore } from "react";
import { attachmentName } from "../lib/attachments";
import { frenchList, plural } from "../lib/format";
import { isTauri } from "../lib/links";
import {
  appendDraft,
  attachFiles,
  closeModal,
  getState,
  notify,
  openChannel,
  openModal,
  setState,
  tlKey,
  useStore,
} from "../lib/store";
import { formatMib } from "../lib/uploads";
import { closeSheet, closeTeams } from "./nav";
import { IS_IPHONE } from "./platform";

export interface IncomingFile {
  /** Rang du fichier dans le partage : c’est par lui que le pont le désigne. */
  index: number;
  name: string;
  type: string;
  size: number;
  /** Pourquoi il ne sera pas joint, ou null. */
  refused: string | null;
}

export interface IncomingShare {
  id: string;
  text: string;
  files: IncomingFile[];
  /** Ce que l’agent doit savoir : texte coupé, fichiers laissés de côté. */
  notes: string[];
}

/** Pont de MainActivity. Ses méthodes s’appellent sur l’objet lui-même. */
interface Bridge {
  pendingShare?(): string;
  readShare?(id: string, index: number, offset: number): string | null;
  dropShare?(id: string): void;
  setShareLimit?(bytes: number): void;
}
const bridge = () => (window as { AlpagaAndroid?: Bridge }).AlpagaAndroid;

/** Où attend le partage. Les deux téléphones le décrivent de la même façon. */
interface Source {
  /** Le partage qui attend, en JSON ; vide s’il n’y en a pas. */
  pending(): string | Promise<string>;
  /** Un morceau d’un fichier ; vide à la fin, null s’il manque. */
  read(id: string, index: number, offset: number): Promise<Uint8Array<ArrayBuffer> | null>;
  drop(id: string): void;
  setLimit(bytes: number): void;
}

const ANDROID: Source = {
  pending: () => bridge()?.pendingShare?.() ?? "",
  read: async (id, index, offset) => {
    const chunk = bridge()?.readShare?.(id, index, offset);
    // Le pont bloque la page : entre deux morceaux, elle reprend la main.
    await new Promise((resolve) => window.setTimeout(resolve));
    return typeof chunk === "string" ? Uint8Array.from(atob(chunk), (c) => c.charCodeAt(0)) : null;
  },
  drop: (id) => bridge()?.dropShare?.(id),
  setLimit: (bytes) => bridge()?.setShareLimit?.(bytes),
};

const IPHONE: Source = {
  pending: () => invoke<string>("share_pending").catch(() => ""),
  read: (id, index, offset) =>
    invoke<ArrayBuffer>("share_read", { id, index, offset }).then(
      (bytes) => new Uint8Array(bytes),
      () => null,
    ),
  drop: (id) => void invoke("share_drop", { id }).catch(() => {}),
  setLimit: (bytes) => void invoke("share_limit", { bytes }).catch(() => {}),
};

function source(): Source | null {
  if (bridge()?.pendingShare) return ANDROID;
  return IS_IPHONE && isTauri() ? IPHONE : null;
}

/** Au-delà, un partage oublié (app arrêtée avant la connexion) n’est plus proposé. */
const EXPIRES = 60 * 60_000;
const MAX_NAME = 120;

/**
 * Nom d’un fichier reçu : ni chemin, ni caractère invisible ou de contrôle, ni point en tête,
 * et une longueur raisonnable, extension gardée. Il part avec le fichier.
 */
export function sharedName(raw: string): string {
  const last = raw.split(/[/\\]/).pop() ?? "";
  const name = attachmentName(last.replace(/\p{Cs}/gu, "_")).trim().replace(/^[.\s]+/, "");
  if (!name) return "Fichier partagé";
  const letters = Array.from(name);
  if (letters.length <= MAX_NAME) return name;
  const extension = /\.[a-z0-9]{1,8}$/i.exec(name)?.[0] ?? "";
  return letters.slice(0, MAX_NAME - extension.length).join("") + extension;
}

/** Type annoncé, s’il en a la forme ; sinon aucun, et le moteur s’en tient au contenu. */
export const sharedType = (raw: string): string => (/^[a-z]+\/[a-z0-9][\w.+-]*$/i.test(raw) ? raw.toLowerCase() : "");

/** Texte reçu : fins de ligne ordinaires, sans caractère de contrôle. */
export const sharedText = (raw: string): string =>
  raw
    .replace(/\r\n?/g, "\n")
    .replace(/(?![\n\t])\p{Cc}|\p{Cs}/gu, "")
    .trim();

function refusal(reason: unknown, limit: number): string | null {
  if (reason === undefined) return null;
  if (reason === "taille") return `trop volumineux, ${formatMib(limit)} au plus`;
  if (reason === "total") return "de trop : les fichiers partagés sont trop lourds ensemble";
  return "illisible";
}

const text = (value: unknown): string => (typeof value === "string" ? value : "");
const number = (value: unknown): number => (typeof value === "number" && value > 0 ? value : 0);

/** Le partage décrit par Android, ou null s’il n’y en a pas de lisible. */
export function readManifest(json: Record<string, unknown>): IncomingShare | null {
  const id = text(json.id);
  if (!id) return null;
  const limit = number(json.limit);
  const files = (Array.isArray(json.files) ? (json.files as Record<string, unknown>[]) : []).map((f, index) => ({
    index,
    name: sharedName(text(f.name)),
    type: sharedType(text(f.type)),
    size: number(f.size),
    refused: refusal(f.refused, limit),
  }));
  const notes: string[] = [];
  if (json.cut === true) notes.push("Le texte partagé est trop long : sa fin a été coupée.");
  const skipped = number(json.skipped);
  if (skipped) {
    notes.push(`${plural(skipped, "autre fichier laissé", "autres fichiers laissés")} de côté : ${files.length} au plus par partage.`);
  }
  return { id, text: sharedText(text(json.text)), files, notes };
}

/** Il reste quelque chose à mettre dans un canal. */
export const usable = (share: IncomingShare) => !!share.text || share.files.some((f) => !f.refused);

/** Ce qui est partagé, en quelques mots : « photo.jpg », « 3 fichiers », « Un texte ». */
export function shareTitle(share: IncomingShare): string {
  if (share.files.length === 1) return share.files[0].name;
  if (share.files.length) return plural(share.files.length, "fichier", "fichiers");
  return "Un texte";
}

// ---------------------------------------------------------------- le partage qui attend

let current: IncomingShare | null = null;
const listeners = new Set<() => void>();

function set(share: IncomingShare | null) {
  current = share;
  listeners.forEach((listener) => listener());
}

export const useIncoming = () =>
  useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    () => current,
  );

let slow: number | undefined;
let again: number | undefined;
/** Partages déjà placés ou abandonnés : une lecture partie avant ne les propose pas à nouveau. */
const done = new Set<string>();
let reading: Promise<void> = Promise.resolve();

/**
 * Demande au téléphone ce qui attend : au démarrage de la page, à chaque `alpaga-partage`
 * d’Android, et sur iPhone chaque fois qu’Alpaga revient à l’écran. Une lecture à la fois.
 */
export function checkIncoming(): Promise<void> {
  const read = async () => {
    // Perdu : l’agent le sait, puis un partage plus ancien, s’il attend toujours, est proposé.
    const lost = await readPending(null);
    if (lost) await readPending(lost);
  };
  // Une lecture ratée n’empêche pas les suivantes.
  reading = reading.then(read).catch(() => {});
  return reading;
}

/**
 * Lit ce que le téléphone a à dire, et rend le message affiché s’il annonce un partage perdu ; il ne
 * l’annonce qu’une fois. `lost` : ce message, à la seconde lecture. Un seul s’affiche à la
 * fois : celui-là ne doit pas être remplacé avant d’avoir été vu.
 */
async function readPending(lost: string | null): Promise<string | null> {
  const from = source();
  const pending = await from?.pending();
  window.clearTimeout(slow);
  window.clearTimeout(again);
  if (!pending) return null;
  let json: Record<string, unknown>;
  try {
    json = JSON.parse(pending) as Record<string, unknown>;
  } catch {
    return null;
  }
  if (json.receiving === true) {
    // Un fichier rangé en ligne se télécharge d’abord : un mot, s’il le faut.
    slow = window.setTimeout(() => notify("Réception du partage…"), 600);
    // Android prévient à la fin de la copie ; l’iPhone, non.
    if (from === IPHONE) again = window.setTimeout(() => void checkIncoming(), 1000);
    return null;
  }
  if (json.failed === true) {
    const message = "Le partage n’a pas pu être reçu. Il manque peut-être de la place sur le téléphone.";
    notify(message);
    return message;
  }
  if (json.interrupted === true) {
    const message = "Un partage a été interrompu avant la fin. Partagez-le à nouveau.";
    notify(message);
    return message;
  }
  const share = readManifest(json);
  if (!share || share.id === current?.id || done.has(share.id)) return null;
  if (Date.now() - number(json.at) > EXPIRES) {
    from?.drop(share.id);
    notify(
      lost
        ? `${lost} Un autre, reçu il y a plus d’une heure, a été effacé.`
        : "Un partage reçu il y a plus d’une heure a été effacé. Partagez-le à nouveau.",
    );
    return null;
  }
  // Après une perte, ce remplacement-là est plus ancien : il ne compte plus.
  if (json.replaced === true && !lost) notify("Ce partage remplace le précédent, qui n’avait pas été placé dans un canal.");
  set(share);
  return null;
}

/** Efface la copie gardée par le téléphone et oublie le partage. */
export function dropIncoming(share: IncomingShare) {
  done.add(share.id);
  source()?.drop(share.id);
  if (current?.id === share.id) set(null);
}

/** Abandonné par l’agent : la fenêtre fermée, ou « Abandonner » avant la connexion. */
export function abandonIncoming(share: IncomingShare) {
  dropIncoming(share);
  if (usable(share)) notify("Partage abandonné : rien n’a été envoyé.");
}

/** Lit un fichier du partage dans la mémoire de la page, un morceau à la fois. */
async function readFile(share: IncomingShare, file: IncomingFile): Promise<File> {
  const from = source();
  const parts: Uint8Array<ArrayBuffer>[] = [];
  let read = 0;
  while (read < file.size) {
    const bytes = await from?.read(share.id, file.index, read);
    // Vide avant la fin, ou absent : la copie n’est plus là.
    if (!bytes?.length) throw new Error("copie incomplète");
    parts.push(bytes);
    read += bytes.length;
  }
  return new File(parts, file.name, { type: file.type });
}

/**
 * Met le partage dans la zone de saisie du canal choisi, puis efface la copie. Rien n’est
 * envoyé. Rend l’erreur à afficher, ou null.
 */
export async function placeIncoming(share: IncomingShare, roomId: string): Promise<string | null> {
  const files: File[] = [];
  const lost: string[] = [];
  for (const file of share.files) {
    if (file.refused) continue;
    try {
      files.push(await readFile(share, file));
    } catch {
      lost.push(file.name);
    }
  }
  // Abandonné ou remplacé pendant la lecture : la fenêtre n’est plus là.
  if (current?.id !== share.id) return null;
  if (lost.length) return `Impossible de lire ${frenchList(lost)}. Partagez à nouveau depuis l’autre app.`;
  dropIncoming(share);
  void openChannel(roomId, true);
  await attachFiles(tlKey(roomId, null), files);
  if (share.text) await appendDraft(roomId, share.text);
  return null;
}

/**
 * Propose le partage qui attend dès que la session est ouverte, par-dessus ce qui est à
 * l’écran. La fenêtre fermée sans choix, il est abandonné, et l’agent le sait.
 */
export function useIncomingShare() {
  const share = useIncoming();
  const ready = useStore((s) => s.session.kind === "ready");
  const open = useStore((s) => s.modal === "incoming-share");
  // Celle de la démo ne vaut pas pour le compte.
  const limit = useStore((s) => (s.mode === "tauri" ? s.uploadLimit : null));
  const offered = useRef<string | null>(null);
  useEffect(() => {
    const check = () => {
      if (document.visibilityState === "visible") void checkIncoming();
    };
    void checkIncoming();
    window.addEventListener("alpaga-partage", checkIncoming);
    // L’extension de l’iPhone ne prévient pas la page : l’agent ouvre Alpaga, qui regarde.
    if (IS_IPHONE) document.addEventListener("visibilitychange", check);
    return () => {
      window.removeEventListener("alpaga-partage", checkIncoming);
      document.removeEventListener("visibilitychange", check);
    };
  }, []);
  // Le téléphone refuse un fichier trop lourd avant de le copier : il lui faut la limite du serveur.
  useEffect(() => {
    if (limit) source()?.setLimit(limit);
  }, [limit]);
  useEffect(() => {
    if (!share) return;
    if (offered.current === share.id) {
      if (!open) abandonIncoming(share);
      return;
    }
    if (!ready) return;
    offered.current = share.id;
    closeSheet();
    closeTeams();
    if (getState().showRecovery) setState({ showRecovery: false });
    // Fermer dans les règles : la question des fichiers non nettoyés attend sa réponse (#450).
    if (getState().modal && !open) closeModal();
    openModal("incoming-share");
  }, [share, ready, open]);
}
