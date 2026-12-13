// Essai de la passerelle sans réseau : Apple et Google sont remplacés par de
// faux serveurs, et les clés sont créées pour l'essai.
// Lancer depuis ce dossier : `npm test` (Node 23.6 ou plus, qui lit le TypeScript).
import assert from "node:assert/strict";
import { afterEach, beforeEach, test } from "node:test";

const ANDROID = "fr.gouv.social.alpaga.android";
const COMPTE = "passerelle@alpaga-essai.iam.gserviceaccount.com";
const GOOGLE_TOKEN = "https://oauth2.googleapis.com/token";
const FCM_SEND = "https://fcm.googleapis.com/v1/projects/alpaga-essai/messages:send";

/** Jeton FCM de l'essai : son début dit comment le faux Google répond. */
const jeton = (sorte) => `${sorte}:APA91b${"x".repeat(40)}`;

let copie = 0;
/** Une copie neuve du Worker, sans jeton gardé en mémoire. */
async function passerelle() {
  return (await import(`../src/index.ts?copie=${copie++}`)).default;
}

async function pem(key) {
  const der = Buffer.from(await crypto.subtle.exportKey("pkcs8", key)).toString("base64");
  return `-----BEGIN PRIVATE KEY-----\n${der.match(/.{1,64}/g).join("\n")}\n-----END PRIVATE KEY-----\n`;
}

const google = await crypto.subtle.generateKey(
  { name: "RSASSA-PKCS1-v1_5", modulusLength: 2048, publicExponent: new Uint8Array([1, 0, 1]), hash: "SHA-256" },
  true,
  ["sign", "verify"],
);
const apple = await crypto.subtle.generateKey({ name: "ECDSA", namedCurve: "P-256" }, true, ["sign", "verify"]);
const env = {
  APNS_KEY: await pem(apple.privateKey),
  APNS_KEY_ID: "ESSAI00001",
  APNS_TEAM_ID: "EQUIPE0001",
  APNS_TOPIC: "fr.gouv.social.alpaga",
  FCM_SERVICE_ACCOUNT: JSON.stringify({
    type: "service_account",
    project_id: "alpaga-essai",
    client_email: COMPTE,
    private_key: await pem(google.privateKey),
  }),
};

/** Vérifie la signature d'un JWT et rend son en-tête et ses revendications. */
async function jwt(token, algorithm, publicKey) {
  const [header, claims, signature] = token.split(".");
  const signed = new TextEncoder().encode(`${header}.${claims}`);
  assert.ok(await crypto.subtle.verify(algorithm, publicKey, Buffer.from(signature, "base64url"), signed));
  const decode = (part) => JSON.parse(Buffer.from(part, "base64url").toString());
  return { header: decode(header), claims: decode(claims) };
}

function erreurFcm(status, errorCode, ...details) {
  const fcmError = { "@type": "type.googleapis.com/google.firebase.fcm.v1.FcmError", errorCode };
  return Response.json({ error: { code: status, details: [fcmError, ...details] } }, { status });
}

function champInvalide(field) {
  return { "@type": "type.googleapis.com/google.rpc.BadRequest", fieldViolations: [{ field }] };
}

/** Réponses du faux FCM, d'après le début du jeton d'appareil. */
function reponseFcm(token, authorization) {
  switch (token.split(":")[0]) {
    case "desinscrit":
      return erreurFcm(404, "UNREGISTERED");
    case "invalide":
      return erreurFcm(400, "INVALID_ARGUMENT", champInvalide("message.token"));
    case "autre-projet":
      return erreurFcm(403, "SENDER_ID_MISMATCH");
    case "mauvaise-requete":
      return erreurFcm(400, "INVALID_ARGUMENT", champInvalide("message.data"));
    case "sature":
      return erreurFcm(429, "QUOTA_EXCEEDED");
    case "expire":
      if (authorization === "Bearer acces-1") {
        return Response.json({ error: { code: 401, status: "UNAUTHENTICATED" } }, { status: 401 });
      }
  }
  return Response.json({ name: "projects/alpaga-essai/messages/0:1" });
}

let appels;
let journal;

beforeEach(() => {
  appels = { jetons: 0, fcm: [], apple: [] };
  journal = [];
  console.log = (...lignes) => journal.push(lignes.join(" "));
  globalThis.fetch = async (input, init) => {
    const url = String(input);
    if (url === GOOGLE_TOKEN) {
      const form = new URLSearchParams(String(init.body));
      assert.equal(form.get("grant_type"), "urn:ietf:params:oauth:grant-type:jwt-bearer");
      const { header, claims } = await jwt(form.get("assertion"), "RSASSA-PKCS1-v1_5", google.publicKey);
      assert.equal(header.alg, "RS256");
      assert.equal(claims.iss, COMPTE);
      assert.equal(claims.aud, GOOGLE_TOKEN);
      assert.equal(claims.scope, "https://www.googleapis.com/auth/firebase.messaging");
      assert.equal(claims.exp - claims.iat, 3600);
      appels.jetons++;
      return Response.json({ access_token: `acces-${appels.jetons}`, expires_in: 3599, token_type: "Bearer" });
    }
    if (url === FCM_SEND) {
      const { message } = JSON.parse(init.body);
      appels.fcm.push({ authorization: init.headers.authorization, message });
      return reponseFcm(message.token, init.headers.authorization);
    }
    if (url.startsWith("https://api.sandbox.push.apple.com/3/device/")) {
      appels.apple.push({ url, headers: init.headers, payload: JSON.parse(init.body) });
      return new Response(null, { status: 200 });
    }
    throw new Error(`adresse inattendue : ${url}`);
  };
});

// La passerelle n'écrit dans ses journaux ni jeton d'appareil ni identifiant Matrix.
afterEach(() => {
  for (const ligne of journal) assert.doesNotMatch(ligne, /APA91b|court|abab|:essai|\$m/);
});

async function notifier(worker, notification, environnement = env) {
  const request = new Request("https://passerelle.essai/_matrix/push/v1/notify", {
    method: "POST",
    body: JSON.stringify({ notification }),
  });
  const response = await worker.fetch(request, environnement);
  return { status: response.status, corps: await response.json() };
}

const android = (sorte) => ({ app_id: ANDROID, pushkey: jeton(sorte) });

test("Android : message de données prioritaire, jeton d'accès gardé", async () => {
  const worker = await passerelle();
  const message = { event_id: "$message", room_id: "!salon:essai", prio: "high", counts: { unread: 3 } };
  for (const sorte of ["valide-1", "valide-2"]) {
    const { status, corps } = await notifier(worker, { ...message, devices: [android(sorte)] });
    assert.equal(status, 200);
    assert.deepEqual(corps, { rejected: [] });
  }
  assert.equal(appels.jetons, 1);
  assert.deepEqual(
    appels.fcm.map(({ message }) => message.token),
    [jeton("valide-1"), jeton("valide-2")],
  );
  for (const { authorization, message: envoi } of appels.fcm) {
    assert.equal(authorization, "Bearer acces-1");
    assert.deepEqual(envoi.data, { unread: "3", room_id: "!salon:essai", event_id: "$message" });
    assert.deepEqual(envoi.android, { priority: "HIGH" });
    assert.equal(envoi.notification, undefined);
  }
});

test("Android : nombre de non-lus seul, en priorité normale", async () => {
  const worker = await passerelle();
  const { status } = await notifier(worker, { counts: { unread: 0 }, devices: [android("valide")] });
  assert.equal(status, 200);
  assert.deepEqual(appels.fcm[0].message.data, { unread: "0" });
  assert.deepEqual(appels.fcm[0].message.android, { priority: "NORMAL" });
});

test("Android : message peu prioritaire selon le serveur, en priorité normale", async () => {
  const worker = await passerelle();
  await notifier(worker, { event_id: "$m", prio: "low", devices: [android("valide")] });
  assert.deepEqual(appels.fcm[0].message.android, { priority: "NORMAL" });
});

test("Android : jetons refusés par Google renvoyés au serveur, et eux seuls", async () => {
  const worker = await passerelle();
  const devices = ["desinscrit", "invalide", "autre-projet", "mauvaise-requete", "valide"].map(android);
  const { status, corps } = await notifier(worker, { event_id: "$m", room_id: "!s:essai", devices });
  assert.equal(status, 200);
  assert.deepEqual(corps.rejected, [jeton("desinscrit"), jeton("invalide"), jeton("autre-projet")]);
});

test("Android : Google saturé, le serveur réessaiera", async () => {
  const worker = await passerelle();
  const { status, corps } = await notifier(worker, { event_id: "$m", devices: [android("sature")] });
  assert.equal(status, 502);
  assert.equal(corps.errcode, "M_UNKNOWN");
});

test("Android : jeton d'accès refusé par FCM, un nouveau, une fois", async () => {
  const worker = await passerelle();
  const { status, corps } = await notifier(worker, { event_id: "$m", devices: [android("expire")] });
  assert.equal(status, 200);
  assert.deepEqual(corps, { rejected: [] });
  assert.equal(appels.jetons, 2);
  assert.deepEqual(
    appels.fcm.map(({ authorization }) => authorization),
    ["Bearer acces-1", "Bearer acces-2"],
  );
});

test("Android sans clé du compte de service : notification ignorée, abonnement gardé", async () => {
  const worker = await passerelle();
  const { FCM_SERVICE_ACCOUNT: _, ...sansFcm } = env;
  const { status, corps } = await notifier(worker, { event_id: "$m", devices: [android("valide")] }, sansFcm);
  assert.equal(status, 200);
  assert.deepEqual(corps, { rejected: [] });
  assert.equal(appels.jetons + appels.fcm.length, 0);
  assert.match(journal.join("\n"), /FCM non configuré/);
});

test("Android : jeton d'appareil mal formé refusé sans appeler Google", async () => {
  const worker = await passerelle();
  const { corps } = await notifier(worker, { event_id: "$m", devices: [{ app_id: ANDROID, pushkey: "court" }] });
  assert.deepEqual(corps.rejected, ["court"]);
  assert.equal(appels.jetons + appels.fcm.length, 0);
});

test("iPhone : toujours relayé par Apple", async () => {
  const worker = await passerelle();
  const pushkey = "ab".repeat(32);
  const notification = {
    event_id: "$m",
    room_id: "!s:essai",
    counts: { unread: 1 },
    devices: [{ app_id: "fr.gouv.social.alpaga.ios.dev", pushkey }],
  };
  const { status, corps } = await notifier(worker, notification);
  assert.equal(status, 200);
  assert.deepEqual(corps, { rejected: [] });
  assert.equal(appels.fcm.length, 0);
  const [{ url, headers, payload }] = appels.apple;
  assert.equal(url, `https://api.sandbox.push.apple.com/3/device/${pushkey}`);
  assert.equal(headers["apns-topic"], "fr.gouv.social.alpaga");
  const bearer = headers.authorization.replace(/^bearer /, "");
  const { header, claims } = await jwt(bearer, { name: "ECDSA", hash: "SHA-256" }, apple.publicKey);
  assert.equal(header.kid, "ESSAI00001");
  assert.equal(claims.iss, "EQUIPE0001");
  assert.equal(payload.aps.badge, 1);
  assert.equal(payload.event_id, "$m");
});

test("réseau coupé : 502, et le journal ne cite ni l'adresse ni la requête", async () => {
  const worker = await passerelle();
  // Le message d'erreur cite l'adresse et le corps de la requête, donc le jeton
  // de l'appareil : le journal ne doit garder que le type de l'erreur.
  const fauxGoogle = globalThis.fetch;
  globalThis.fetch = async (input, init) => {
    if (String(input) === GOOGLE_TOKEN) return fauxGoogle(input, init);
    throw new TypeError(`Network connection lost: ${input} ${init?.body ?? ""}`);
  };
  const iphone = { app_id: "fr.gouv.social.alpaga.ios.dev", pushkey: "ab".repeat(32) };
  for (const device of [iphone, android("valide")]) {
    const { status } = await notifier(worker, { event_id: "$m", room_id: "!s:essai", devices: [device] });
    assert.equal(status, 502);
  }
  assert.deepEqual(journal, [
    "APNs injoignable (fr.gouv.social.alpaga.ios.dev) : TypeError",
    `Google injoignable (${ANDROID}) : TypeError`,
  ]);
});

test("Android : Google ne donne pas de jeton d'accès (503), le serveur réessaiera", async () => {
  const worker = await passerelle();
  globalThis.fetch = async (input) => {
    if (String(input) === GOOGLE_TOKEN) return new Response("", { status: 503 });
    throw new Error(`adresse inattendue : ${input}`);
  };
  const { status } = await notifier(worker, { event_id: "$m", devices: [android("valide")] });
  assert.equal(status, 502);
  assert.match(journal.join("\n"), /jeton d'accès FCM : Google 503/);
});

test("Android : clé du compte de service refusée par Google, notification ignorée", async () => {
  const worker = await passerelle();
  globalThis.fetch = async (input) => {
    if (String(input) === GOOGLE_TOKEN) return Response.json({ error: "invalid_grant" }, { status: 400 });
    throw new Error(`adresse inattendue : ${input}`);
  };
  const { status, corps } = await notifier(worker, { event_id: "$m", devices: [android("valide")] });
  assert.equal(status, 200);
  assert.deepEqual(corps, { rejected: [] });
  assert.match(journal.join("\n"), /refusé par Google : 400/);
});
