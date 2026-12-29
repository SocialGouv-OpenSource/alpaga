// La part LiveKit de l'appel : le jeton, la connexion, le chiffrement.

import { LogLevel, Room, RoomEvent, setLogLevel, type BaseKeyProvider } from "livekit-client";
import EncryptionWorker from "livekit-client/e2ee-worker?worker";
import type { MatrixClient } from "matrix-js-sdk/lib/matrix";
import { encrypting, failureOf } from "./encryption";
import { withoutTrailingSlashes, type Settings } from "./settings";

/** Le temps laissé au service d'appel pour répondre : `fetch` n'en met pas de lui-même. */
const SEAT_MS = 15_000;

/** Échange un jeton OpenID, qui dit qui on est, contre une place sur le serveur vidéo. */
export async function fetchSeat(
  client: Pick<MatrixClient, "getOpenIdToken">,
  service: string,
  { room, device }: Settings,
): Promise<{ url: string; jwt: string }> {
  const openid = await client.getOpenIdToken();
  const late = new AbortController();
  const timer = setTimeout(() => late.abort(), SEAT_MS);
  let read: { url?: unknown; jwt?: unknown };
  try {
    const answer = await fetch(`${withoutTrailingSlashes(service)}/sfu/get`, {
      method: "POST",
      // Suivi, un renvoi redonnerait le jeton OpenID à l'adresse indiquée (le moteur refuse de même).
      redirect: "error",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ room, openid_token: openid, device_id: device }),
      signal: late.signal,
    });
    if (!answer.ok) throw new Error(`le service d'appel répond ${answer.status}`);
    read = (await answer.json()) as { url?: unknown; jwt?: unknown };
  } finally {
    clearTimeout(timer);
  }
  if (typeof read.url !== "string" || typeof read.jwt !== "string") throw new Error("réponse du service d'appel illisible");
  return { url: read.url, jwt: read.jwt };
}

/**
 * Une salle LiveKit dont tout ce qui part est chiffré. Sans clé, LiveKit jette l'image. Elle n'est
 * rendue qu'une fois le chiffrement confirmé par son fil ; `failure` échoue si ce fil tombe ensuite.
 *
 * `stop` arrête son fil de chiffrement, que LiveKit laisse à qui l'a créé : sans cela, celui
 * d'une salle abandonnée tournerait encore, et recevrait les clés suivantes.
 */
export async function encryptedRoom(keyProvider: BaseKeyProvider) {
  // Ses lignes portent les identités des participants : rien n'en sort.
  setLogLevel(LogLevel.silent);
  const worker = new EncryptionWorker();
  const failure = failureOf(worker);
  const room = new Room({
    // `e2ee`, et non `encryption` : le son et l'image seulement, comme MSC4195.
    e2ee: { keyProvider, worker },
    dynacast: true,
  });
  const stop = () => worker.terminate();
  try {
    await encrypting(room, failure);
  } catch (error) {
    stop();
    throw error;
  }
  return { room, stop, failure };
}

/**
 * Entre dans la salle vidéo. Son fil de chiffrement s'arrête avec elle, ou si l'entrée échoue.
 * `broken` : ce fil est tombé après l'entrée.
 */
export async function joinRoom(keyProvider: BaseKeyProvider, seat: { url: string; jwt: string }, broken: () => void): Promise<Room> {
  const { room, stop, failure } = await encryptedRoom(keyProvider);
  room.once(RoomEvent.Disconnected, stop);
  try {
    await Promise.race([room.connect(seat.url, seat.jwt), failure]);
  } catch (error) {
    await room.disconnect(true).catch(() => undefined);
    stop();
    throw error;
  }
  failure.catch(broken);
  return room;
}
