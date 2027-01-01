// Rien ne part avant que le fil de chiffrement de LiveKit ait dit qu'il chiffre : sans lui, un
// navigateur peut laisser partir le son et l'image tels quels.

import { RoomEvent, type Room } from "livekit-client";

/** Le temps laissé au fil pour répondre, chargement de son fichier compris : il est dans l'app. */
export const ENCRYPTION_MS = 10_000;

/** Ce que nous envoyons n'est pas sûr d'être chiffré : l'appel s'arrête. */
export class EncryptionFailed extends Error {
  constructor() {
    super("le chiffrement de l'appel ne fonctionne pas");
  }
}

/**
 * La panne du fil lui-même : son fichier ne se charge pas, ou il plante. C'est l'événement `error`
 * du fil. Un échec à déchiffrer quelqu'un d'autre (clé manquante ou en retard) arrive par un message
 * du fil, que LiveKit redit dans `RoomEvent.EncryptionError` : ce n'est pas une panne, et l'appel
 * continue.
 */
export function failureOf(worker: Worker): Promise<never> {
  const failure = new Promise<never>((_, reject) => worker.addEventListener("error", () => reject(new EncryptionFailed())));
  // Une panne que personne n'attend encore n'est pas une erreur perdue.
  failure.catch(() => undefined);
  return failure;
}

/**
 * Aboutit quand le fil a confirmé que notre chiffrement est actif : `isE2EEEnabled` ne passe à vrai
 * qu'à sa réponse, et non au retour de `setE2EEEnabled`.
 */
export function encrypting(room: Room, failure: Promise<never>): Promise<void> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const confirmed = new Promise<void>((resolve, reject) => {
    const refuse = () => reject(new EncryptionFailed());
    const check = () => {
      if (room.isE2EEEnabled) resolve();
    };
    timer = setTimeout(refuse, ENCRYPTION_MS);
    room.on(RoomEvent.ParticipantEncryptionStatusChanged, check);
    room.setE2EEEnabled(true).then(check, refuse);
  });
  return Promise.race([confirmed, failure]).finally(() => clearTimeout(timer));
}
