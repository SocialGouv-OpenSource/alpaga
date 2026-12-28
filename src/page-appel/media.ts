// La part LiveKit de l'appel : le jeton, la connexion, le chiffrement.

import { LogLevel, Room, RoomEvent, setLogLevel, type BaseKeyProvider } from "livekit-client";
import EncryptionWorker from "livekit-client/e2ee-worker?worker";
import type { MatrixClient } from "matrix-js-sdk/lib/matrix";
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
 * Une salle LiveKit dont tout ce qui part est chiffré. Sans clé, LiveKit jette l'image.
 *
 * `stop` arrête son fil de chiffrement, que LiveKit laisse à qui l'a créé : sans cela, celui
 * d'une salle abandonnée tournerait encore, et recevrait les clés suivantes.
 */
export async function encryptedRoom(keyProvider: BaseKeyProvider): Promise<{ room: Room; stop: () => void }> {
  // Ses lignes portent les identités des participants : rien n'en sort.
  setLogLevel(LogLevel.silent);
  const worker = new EncryptionWorker();
  const room = new Room({
    // `e2ee`, et non `encryption` : le son et l'image seulement, comme MSC4195.
    e2ee: { keyProvider, worker },
    dynacast: true,
  });
  await room.setE2EEEnabled(true);
  return { room, stop: () => worker.terminate() };
}

/** Entre dans la salle vidéo. Son fil de chiffrement s'arrête avec elle, ou si l'entrée échoue. */
export async function joinRoom(keyProvider: BaseKeyProvider, seat: { url: string; jwt: string }): Promise<Room> {
  const { room, stop } = await encryptedRoom(keyProvider);
  room.once(RoomEvent.Disconnected, stop);
  try {
    await room.connect(seat.url, seat.jwt);
  } catch (error) {
    await room.disconnect(true).catch(() => undefined);
    stop();
    throw error;
  }
  return room;
}
