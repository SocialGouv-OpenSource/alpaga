// Garder une pièce jointe au téléphone (#336) : la partager par la feuille du système, ou,
// sous Android 10 et plus, l’enregistrer dans Téléchargements. Le moteur en écrit une copie
// déchiffrée dans le cache de l’app, après le feu vert de l’antivirus ; le système la prend
// de là. Sur iPhone, la feuille de partage propose aussi « Enregistrer l’image » et
// « Enregistrer dans Fichiers ».

import { type Ref, useState } from "react";
import { IconDownload, IconShareAndroid, IconShareIos } from "../components/icons";
import { errorText } from "../lib/format";
import { mediaExport, mediaShare, notify } from "../lib/store";
import { IS_ANDROID, IS_MOBILE } from "./platform";

/** Pont de MainActivity (Android). Ses méthodes s’appellent sur l’objet lui-même. */
interface Bridge {
  share?(path: string): boolean;
  canSaveToDownloads?(): boolean;
  saveToDownloads?(path: string, id: string): void;
}
const bridge = () => (window as { AlpagaAndroid?: Bridge }).AlpagaAndroid;

/**
 * Partager : la feuille d’Android, par le pont. Sur iPhone, la feuille d’iOS (par le moteur,
 * `media_share`) sort de l’écran en portrait tant que l’app n’a pas le cycle de vie UIScene :
 * le partage y attend #469.
 */
export const canShare = () => IS_MOBILE && IS_ANDROID && typeof bridge()?.share === "function";

/** Enregistrer dans Téléchargements : Android 10 et plus, sans autorisation à demander. */
export const canSaveToDownloads = () => IS_ANDROID && bridge()?.canSaveToDownloads?.() === true;

/** L’icône du partage du système : trois points reliés (Android), la boîte et la flèche (iPhone). */
export const IconShare = ({ size }: { size?: number }) =>
  IS_ANDROID ? <IconShareAndroid size={size} /> : <IconShareIos size={size} />;

/** La copie peut tarder (fichier pas encore téléchargé) : un mot, s’il le faut. */
async function prepared<T>(work: () => Promise<T>): Promise<T> {
  const slow = window.setTimeout(() => notify("Préparation du fichier…"), 600);
  try {
    return await work();
  } finally {
    window.clearTimeout(slow);
  }
}

/** Partage la pièce jointe d’un message par la feuille du système. */
export async function shareAttachment(eventId: string): Promise<void> {
  try {
    if (!IS_ANDROID) {
      await prepared(() => mediaShare(eventId));
      return;
    }
    const path = await prepared(() => mediaExport(eventId));
    if (!bridge()?.share?.(path)) throw new Error("partage indisponible");
  } catch (e) {
    notify(`Le partage a échoué : ${errorText(e)}`);
  }
}

/** Android : enregistre la pièce jointe d’un message dans Téléchargements. */
export async function saveToDownloads(eventId: string): Promise<void> {
  try {
    const path = await prepared(() => mediaExport(eventId));
    const name = await androidSave(path);
    notify(`Enregistré dans Téléchargements : ${name}`);
  } catch (e) {
    notify(`L’enregistrement a échoué : ${errorText(e)}`);
  }
}

let saves = 0;

/** Android copie le fichier hors du fil de la page, puis le signale (`alpaga-download`). */
function androidSave(path: string): Promise<string> {
  const android = bridge();
  if (typeof android?.saveToDownloads !== "function") {
    return Promise.reject(new Error("Téléchargements indisponible"));
  }
  const id = String(++saves);
  return new Promise((resolve, reject) => {
    const done = (event: Event) => {
      const detail = (event as CustomEvent<{ id?: string; name?: string | null }>).detail;
      if (detail?.id !== id) return;
      window.removeEventListener("alpaga-download", done);
      if (detail.name) resolve(detail.name);
      else reject(new Error("Android n’a pas pu écrire le fichier"));
    };
    window.addEventListener("alpaga-download", done);
    android.saveToDownloads?.(path, id);
  });
}

/**
 * Boutons pour garder une pièce jointe saine : « Enregistrer dans Téléchargements »
 * (Android 10 et plus) et « Partager ». `name` : le nom du fichier, dans le nom des
 * boutons, quand rien autour ne le dit.
 */
/** `firstRef` : le premier bouton, qui reçoit le focus quand un son est illisible (#835). */
export function KeepButtons({
  eventId,
  name,
  firstRef,
}: {
  eventId: string;
  name?: string;
  firstRef?: Ref<HTMLButtonElement>;
}) {
  const [busy, setBusy] = useState(false);
  if (!canShare()) return null;
  const run = (action: (eventId: string) => Promise<void>) => async () => {
    if (busy) return;
    setBusy(true);
    await action(eventId);
    setBusy(false);
  };
  const of = name ? ` ${name}` : "";
  return (
    <>
      {canSaveToDownloads() && (
        <button
          ref={firstRef}
          type="button"
          className="icon-btn"
          aria-label={`Enregistrer${of} dans Téléchargements`}
          title="Enregistrer dans Téléchargements"
          disabled={busy}
          onClick={run(saveToDownloads)}
        >
          <IconDownload size={20} />
        </button>
      )}
      <button
        ref={canSaveToDownloads() ? undefined : firstRef}
        type="button"
        className="icon-btn"
        aria-label={`Partager${of}`}
        title="Partager"
        disabled={busy}
        onClick={run(shareAttachment)}
      >
        <IconShare size={20} />
      </button>
    </>
  );
}
