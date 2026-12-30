import { KeyProviderEvent } from "livekit-client";
import { expect, it } from "vitest";
import { CallKeys, Keyring } from "./keys";

const OTHER = "@autre:exemple.fr:LA";
const OWN = "@moi:exemple.fr:ICI";
/** Une clé d'appel : 32 octets, ici tous pareils pour la reconnaître. */
const key = (byte: number, size = 32) => new Uint8Array(size).fill(byte);

it("le trousseau est réglé comme MSC4195 le demande", () => {
  expect(new Keyring().getOptions()).toMatchObject({
    sharedKey: false,
    keySize: 128,
    keyringSize: 256,
    ratchetSalt: "LKFrameEncryptionKey",
    ratchetWindowSize: 0,
    failureTolerance: -1,
  });
});

it("les clés d'un participant sont posées dans leur ordre d'arrivée, sous son identité", async () => {
  const keys = new Keyring();
  const posed: [string | undefined, number | undefined][] = [];
  keys.on(KeyProviderEvent.SetKey, (info) => posed.push([info.participantIdentity, info.keyIndex]));
  for (const index of [3, 0, 255, 1]) void keys.receive(key(index), index, OTHER);
  await keys.settled();
  expect(posed).toEqual([[OTHER, 3], [OTHER, 0], [OTHER, 255], [OTHER, 1]]);
  expect(keys.knows(OTHER)).toBe(true);
});

it("un index hors de 0 à 255, ou une clé qui n'a pas la bonne taille, est écarté", async () => {
  const keys = new Keyring();
  for (const index of [-1, 256, 1.5, Number.NaN]) void keys.receive(key(1), index, OTHER);
  for (const size of [0, 16, 31, 33]) void keys.receive(key(1, size), 0, OTHER);
  await keys.settled();
  expect(keys.getKeys()).toEqual([]);
  expect(keys.knows(OTHER)).toBe(false);
});

/** La session du salon : elle donne chaque clé avec la présence à qui elle est. */
function session() {
  let listener = (..._: unknown[]) => {};
  return {
    on: (_event: string, heard: (...said: unknown[]) => void) => void (listener = heard),
    give: (member: object, identity: string, index = 0, bytes = key(index)) => listener(bytes, index, member, identity),
  };
}

it("notre clé ne compte que si elle vient de la présence en cours", async () => {
  const keys = new CallKeys(OWN);
  const room = session();
  keys.follow(room as unknown as Parameters<CallKeys["follow"]>[0]);
  const [before, after] = [{}, {}];
  keys.entering(before);
  room.give(before, OWN);
  await keys.settled();
  expect(keys.knows(OWN)).toBe(true);

  // Parti, puis revenu pendant qu'un envoi de l'ancienne présence courait encore.
  keys.renew();
  room.give(before, OWN);
  await keys.settled();
  expect(keys.knows(OWN)).toBe(false);
  keys.entering(after);
  room.give(before, OWN);
  await keys.settled();
  expect(keys.knows(OWN)).toBe(false);
  room.give(after, OWN);
  await keys.settled();
  expect(keys.knows(OWN)).toBe(true);
  // Celles des autres ne sont pas triées ainsi.
  room.give({}, OTHER);
  await keys.settled();
  expect(keys.knows(OTHER)).toBe(true);
});

it("un trousseau neuf par entrée : rien de l'appel quitté ne passe à la salle suivante", async () => {
  const keys = new CallKeys(OWN);
  const room = session();
  keys.follow(room as unknown as Parameters<CallKeys["follow"]>[0]);
  const own = {};
  keys.entering(own);
  room.give(own, OWN);
  room.give({}, OTHER);
  await keys.settled();
  const left = keys.ring;
  expect(left.getKeys()).toHaveLength(2);
  keys.renew();
  expect(keys.ring).not.toBe(left);
  expect(keys.ring.getKeys()).toEqual([]);
  expect(keys.knows(OTHER)).toBe(false);
});

it("un écart s'oublie à la clé suivante de cet appareil, pas quand une ancienne est redite", async () => {
  const keys = new CallKeys(OWN);
  const room = session();
  keys.follow(room as unknown as Parameters<CallKeys["follow"]>[0]);
  const member = { userId: "@autre:exemple.fr", deviceId: "LA" };
  const why = () => keys.discarded(member.userId, member.deviceId);
  const first = key(0);
  room.give(member, OTHER, 0, first);
  keys.discard(member.userId, member.deviceId, "ecartee");
  // La bibliothèque redit les clés reçues à une salle neuve : le même objet.
  room.give(member, OTHER, 0, first);
  expect(why()).toBe("ecartee");
  room.give(member, OTHER, 1);
  expect(why()).toBeUndefined();
  await keys.settled();
});

it("les écarts gardés sont bornés : les plus anciens partent", () => {
  const keys = new CallKeys(OWN);
  for (let index = 0; index <= 256; index++) keys.discard("@autre:exemple.fr", `D${index}`, "ecartee");
  expect(keys.discarded("@autre:exemple.fr", "D0")).toBeUndefined();
  expect(keys.discarded("@autre:exemple.fr", "D1")).toBe("ecartee");
  expect(keys.discarded("@autre:exemple.fr", "D256")).toBe("ecartee");
  keys.discard("@autre:exemple.fr", "L".repeat(256), "ecartee");
  expect(keys.discarded("@autre:exemple.fr", "L".repeat(256))).toBeUndefined();
});
