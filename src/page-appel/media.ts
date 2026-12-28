// La part LiveKit de l'appel : le jeton, la connexion, le chiffrement.

import { LogLevel, Room, setLogLevel, type BaseKeyProvider } from "livekit-client";
import EncryptionWorker from "livekit-client/e2ee-worker?worker";
import type { MatrixClient } from "matrix-js-sdk/lib/matrix";
import type { Settings } from "./settings";

/** Échange un jeton OpenID, qui dit qui on est, contre une place sur le serveur vidéo. */
export async function fetchSeat(
  client: Pick<MatrixClient, "getOpenIdToken">,
  service: string,
  { room, device }: Settings,
): Promise<{ url: string; jwt: string }> {
  const openid = await client.getOpenIdToken();
  const answer = await fetch(`${service.replace(/\/+$/, "")}/sfu/get`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ room, openid_token: openid, device_id: device }),
  });
  if (!answer.ok) throw new Error(`le service d'appel répond ${answer.status}`);
  const read = (await answer.json()) as { url?: unknown; jwt?: unknown };
  if (typeof read.url !== "string" || typeof read.jwt !== "string") throw new Error("réponse du service d'appel illisible");
  return { url: read.url, jwt: read.jwt };
}

/** Une salle LiveKit dont tout ce qui part est chiffré. Sans clé, LiveKit jette l'image. */
export async function encryptedRoom(keyProvider: BaseKeyProvider): Promise<Room> {
  // Ses lignes portent les identités des participants : rien n'en sort.
  setLogLevel(LogLevel.silent);
  const room = new Room({
    // `e2ee`, et non `encryption` : le son et l'image seulement, comme MSC4195.
    e2ee: { keyProvider, worker: new EncryptionWorker() },
    dynacast: true,
  });
  await room.setE2EEEnabled(true);
  return room;
}
