// Refus de la passerelle (#229) : un appel invalide n'atteint jamais Apple.
// `npm test`, sans dépendance : Node lit le TypeScript directement.
import assert from "node:assert/strict";
import { beforeEach, test } from "node:test";
import gateway from "../src/index.ts";

const NOTIFY = "https://passerelle.test/_matrix/push/v1/notify";
const JSON_TYPE = { "content-type": "application/json" };
const DEVICE = { app_id: "fr.gouv.social.alpaga.ios", pushkey: "ab".repeat(32) };

// Clé de signature jetable, au format du fichier .p8 d'Apple.
const pair = await crypto.subtle.generateKey({ name: "ECDSA", namedCurve: "P-256" }, true, ["sign", "verify"]);
const der = new Uint8Array(await crypto.subtle.exportKey("pkcs8", pair.privateKey));
const KEY = `-----BEGIN PRIVATE KEY-----\n${btoa(String.fromCharCode(...der))}\n-----END PRIVATE KEY-----`;

/** Appels partis chez Apple. */
let apple: string[] = [];
beforeEach(() => {
  apple = [];
  globalThis.fetch = async (input: string | URL | Request) => {
    apple.push(String(input));
    return new Response(null, { status: 200 });
  };
});

/** Environnement du Worker ; `allowed` : réponse de la limite de débit. */
function env(allowed = true) {
  return {
    APNS_KEY: KEY,
    APNS_KEY_ID: "CLE0000000",
    APNS_TEAM_ID: "EQUIPE0000",
    APNS_TOPIC: "fr.gouv.social.alpaga",
    PAR_APPAREIL: { limit: async () => ({ success: allowed }) },
  };
}

function post(body: string, headers: Record<string, string> = JSON_TYPE): Request {
  return new Request(NOTIFY, { method: "POST", headers, body });
}

function notify(devices: unknown[], extra: Record<string, unknown> = {}): Request {
  const notification = { event_id: "$message", room_id: "!salon", counts: { unread: 1 }, devices, ...extra };
  return post(JSON.stringify({ notification }));
}

async function status(request: Request, allowed = true): Promise<number> {
  return (await gateway.fetch(request, env(allowed))).status;
}

test("adresse, méthode et type refusés sans lire le corps", async () => {
  assert.equal(await status(new Request("https://passerelle.test/autre", { method: "POST" })), 404);
  assert.equal(await status(new Request(NOTIFY)), 405);
  assert.equal(await status(post("{}", { "content-type": "text/plain" })), 415);
  assert.equal(await status(post("{}", {})), 415);
  assert.deepEqual(apple, []);
});

test("corps trop gros refusé, longueur annoncée ou non", async () => {
  const big = `{"notification":${" ".repeat(9 * 1024)}}`;
  assert.equal(await status(post(big, { ...JSON_TYPE, "content-length": String(big.length) })), 413);
  const stream = new ReadableStream({
    start(controller) {
      controller.enqueue(new TextEncoder().encode(big));
      controller.close();
    },
  });
  const chunked = new Request(NOTIFY, { method: "POST", headers: JSON_TYPE, body: stream, duplex: "half" } as RequestInit);
  assert.equal(await status(chunked), 413);
  assert.deepEqual(apple, []);
});

test("notification mal formée refusée", async () => {
  for (const request of [
    post("pas du JSON"),
    notify([]),
    notify(Array(6).fill(DEVICE)),
    notify([DEVICE], { event_id: 42 }),
    notify([DEVICE], { room_id: "salon sans point d'exclamation" }),
    notify([DEVICE], { counts: { unread: -1 } }),
  ]) {
    assert.equal(await status(request), 400);
  }
  assert.deepEqual(apple, []);
});

test("appareil invalide ou format complet : le serveur oublie l'abonnement", async () => {
  for (const device of [{ ...DEVICE, app_id: "autre.app" }, { ...DEVICE, pushkey: "pas-un-jeton" }]) {
    const response = await gateway.fetch(notify([device]), env());
    assert.deepEqual(await response.json(), { rejected: [device.pushkey] });
  }
  const full = await gateway.fetch(notify([DEVICE], { content: { body: "texte" } }), env());
  assert.deepEqual(await full.json(), { rejected: [DEVICE.pushkey] });
  assert.deepEqual(apple, []);
});

test("au-delà de la limite par appareil, rien ne part chez Apple", async () => {
  const response = await gateway.fetch(notify([DEVICE]), env(false));
  assert.equal(response.status, 200);
  assert.deepEqual(await response.json(), { rejected: [] });
  assert.deepEqual(apple, []);
});

test("sous la limite, la notification part chez Apple", async () => {
  const response = await gateway.fetch(notify([DEVICE]), env());
  assert.deepEqual(await response.json(), { rejected: [] });
  assert.equal(apple.length, 1);
});
