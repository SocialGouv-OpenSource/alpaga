import { KeyProviderEvent } from "livekit-client";
import { expect, it } from "vitest";
import { CallKeys } from "./keys";

const OTHER = "@autre:exemple.fr:LA";
/** Une clé d'appel : 32 octets, ici tous pareils pour la reconnaître. */
const key = (byte: number, size = 32) => new Uint8Array(size).fill(byte);

it("le trousseau est réglé comme MSC4195 le demande", () => {
  expect(new CallKeys().getOptions()).toMatchObject({
    sharedKey: false,
    keySize: 128,
    keyringSize: 256,
    ratchetSalt: "LKFrameEncryptionKey",
    ratchetWindowSize: 0,
    failureTolerance: -1,
  });
});

it("les clés d'un participant sont posées dans leur ordre d'arrivée, sous son identité", async () => {
  const keys = new CallKeys();
  const posed: [string | undefined, number | undefined][] = [];
  keys.on(KeyProviderEvent.SetKey, (info) => posed.push([info.participantIdentity, info.keyIndex]));
  for (const index of [3, 0, 255, 1]) void keys.receive(key(index), index, OTHER);
  await keys.settled();
  expect(posed).toEqual([[OTHER, 3], [OTHER, 0], [OTHER, 255], [OTHER, 1]]);
  expect(keys.knows(OTHER)).toBe(true);
});

it("un index hors de 0 à 255, ou une clé qui n'a pas la bonne taille, est écarté", async () => {
  const keys = new CallKeys();
  for (const index of [-1, 256, 1.5, Number.NaN]) void keys.receive(key(1), index, OTHER);
  for (const size of [0, 16, 31, 33]) void keys.receive(key(1, size), 0, OTHER);
  await keys.settled();
  expect(keys.getKeys()).toEqual([]);
  expect(keys.knows(OTHER)).toBe(false);
});
