// Passerelle de notifications push d'Alpaga (Cloudflare Worker).
//
// Les serveurs Tchap appellent `POST /_matrix/push/v1/notify` (API « Push
// Gateway » de Matrix) pour chaque message qui concerne une personne abonnée.
// La passerelle réveille alors le téléphone : par Apple (APNs) pour un iPhone,
// par Google (Firebase Cloud Messaging, FCM) pour Android.
//
// Les abonnements sont au format `event_id_only` : le serveur n'envoie que les
// identifiants du salon et du message et le nombre de non-lus, jamais le texte
// ni l'auteur. La notification dit donc seulement « Nouveau message ».

interface Env {
  /** Clé APNs (contenu du fichier .p8), secret : `wrangler secret put APNS_KEY`. */
  APNS_KEY: string;
  /** Identifiant de la clé APNs (Key ID, 10 caractères). */
  APNS_KEY_ID: string;
  /** Équipe Apple qui publie l'app. */
  APNS_TEAM_ID: string;
  /** Identifiant de l'app iOS (bundle id). */
  APNS_TOPIC: string;
  /**
   * Clé du compte de service du projet Firebase (contenu du fichier JSON),
   * secret : `wrangler secret put FCM_SERVICE_ACCOUNT`. Sans elle, les
   * notifications pour Android sont ignorées.
   */
  FCM_SERVICE_ACCOUNT?: string;
}

/** Applications servies, par identifiant de pusher : serveur d'Apple à joindre. */
const APPS: Record<string, string> = {
  // TestFlight et App Store.
  "fr.gouv.social.alpaga.ios": "api.push.apple.com",
  // App installée depuis Xcode.
  "fr.gouv.social.alpaga.ios.dev": "api.sandbox.push.apple.com",
};

/** App Android, servie par FCM : un seul serveur pour toutes les versions. */
const FCM_APP = "fr.gouv.social.alpaga.android";

interface Device {
  app_id: string;
  pushkey: string;
  tweaks?: { sound?: string };
}

interface Notification {
  event_id?: string;
  room_id?: string;
  prio?: "high" | "low";
  counts?: { unread?: number };
  devices: Device[];
}

/** Résultat d'un envoi : remis, jeton à oublier, ou échec passager. */
type Outcome = "sent" | "rejected" | "retry";

export default {
  async fetch(request: Request, env: Env): Promise<Response> {
    const { pathname } = new URL(request.url);
    if (pathname === "/") {
      return new Response("Passerelle de notifications d'Alpaga.\n");
    }
    if (pathname !== "/_matrix/push/v1/notify") {
      return error(404, "M_UNRECOGNIZED", "Adresse inconnue.");
    }
    if (request.method !== "POST") {
      return error(405, "M_UNRECOGNIZED", "Méthode non prise en charge.");
    }
    let notification: Notification;
    try {
      notification = ((await request.json()) as { notification: Notification }).notification;
      if (!Array.isArray(notification?.devices)) throw new Error("devices");
    } catch {
      return error(400, "M_BAD_JSON", "Notification illisible.");
    }

    const outcomes = await Promise.all(
      notification.devices.map(async (device) => ({ device, outcome: await deliver(env, notification, device) })),
    );
    // Échec passager : le serveur renverra la notification plus tard.
    if (outcomes.some(({ outcome }) => outcome === "retry")) {
      return error(502, "M_UNKNOWN", "Apple ou Google n'a pas pu être joint, réessayez.");
    }
    // Jetons refusés par Apple ou Google : le serveur supprime ces abonnements.
    const rejected = outcomes.filter(({ outcome }) => outcome === "rejected").map(({ device }) => device.pushkey);
    return Response.json({ rejected });
  },
};

function error(status: number, errcode: string, message: string): Response {
  return Response.json({ errcode, error: message }, { status });
}

/**
 * Pour le journal : le type d'une erreur, sans son message, qui peut citer
 * l'adresse appelée, `/3/device/<jeton>`, donc le jeton de l'appareil.
 */
function errorName(e: unknown): string {
  return e instanceof Error ? e.name : typeof e;
}

async function deliver(env: Env, notification: Notification, device: Device): Promise<Outcome> {
  if (device.app_id === FCM_APP) return deliverFcm(env, notification, device);
  const host = APPS[device.app_id];
  if (!host || typeof device.pushkey !== "string" || !/^[0-9a-f]{16,200}$/i.test(device.pushkey)) {
    return "rejected";
  }
  const unread = notification.counts?.unread ?? 0;
  // Sans message, le serveur signale seulement un changement du nombre de non-lus.
  const message = Boolean(notification.event_id);
  const payload = message
    ? {
        aps: {
          alert: { body: "Nouveau message" },
          badge: unread,
          ...(device.tweaks?.sound ? { sound: "default" } : {}),
          "thread-id": notification.room_id,
          // Pour une future extension qui affichera l'auteur et le texte.
          "mutable-content": 1,
        },
        room_id: notification.room_id,
        event_id: notification.event_id,
      }
    : { aps: { badge: unread } };
  const priority = message && notification.prio !== "low" ? "10" : "5";

  for (let attempt = 0; attempt < 2; attempt++) {
    let response: Response;
    try {
      response = await fetch(`https://${host}/3/device/${device.pushkey}`, {
        method: "POST",
        headers: {
          authorization: `bearer ${await providerToken(env, attempt > 0)}`,
          "apns-topic": env.APNS_TOPIC,
          "apns-push-type": "alert",
          "apns-priority": priority,
          "content-type": "application/json",
        },
        body: JSON.stringify(payload),
      });
    } catch (e) {
      console.log(`APNs injoignable (${device.app_id}) : ${errorName(e)}`);
      return "retry";
    }
    if (response.ok) return "sent";
    const reason = ((await response.json().catch(() => ({}))) as { reason?: string }).reason ?? "";
    console.log(`APNs ${response.status} ${reason} (${device.app_id})`);
    // Jeton d'authentification expiré ou refusé : un nouveau, une fois.
    if (response.status === 403 && attempt === 0 && /ProviderToken/.test(reason)) continue;
    if (response.status === 410 || ["BadDeviceToken", "DeviceTokenNotForTopic", "Unregistered"].includes(reason)) {
      return "rejected";
    }
    return response.status === 429 || response.status >= 500 ? "retry" : "sent";
  }
  return "retry";
}

// Jeton d'authentification auprès d'Apple (JWT ES256 signé avec la clé .p8).
// Apple refuse qu'il change plus d'une fois toutes les 20 minutes et l'exige
// de moins d'une heure : on le garde 40 minutes.
let cached: { token: string; issuedAt: number } | null = null;
let signingKey: CryptoKey | null = null;

async function providerToken(env: Env, renew: boolean): Promise<string> {
  const now = Math.floor(Date.now() / 1000);
  if (!renew && cached && now - cached.issuedAt < 40 * 60) return cached.token;
  signingKey ??= await crypto.subtle.importKey(
    "pkcs8",
    pemToDer(env.APNS_KEY),
    { name: "ECDSA", namedCurve: "P-256" },
    false,
    ["sign"],
  );
  const header = base64url(JSON.stringify({ alg: "ES256", kid: env.APNS_KEY_ID }));
  const claims = base64url(JSON.stringify({ iss: env.APNS_TEAM_ID, iat: now }));
  const signature = await crypto.subtle.sign(
    { name: "ECDSA", hash: "SHA-256" },
    signingKey,
    new TextEncoder().encode(`${header}.${claims}`),
  );
  const token = `${header}.${claims}.${base64url(new Uint8Array(signature))}`;
  cached = { token, issuedAt: now };
  return token;
}

interface ServiceAccount {
  project_id: string;
  client_email: string;
  private_key: string;
}

/** Réponse d'erreur de l'API FCM v1 : seuls les détails servent. */
interface FcmError {
  error?: { details?: { errorCode?: string; fieldViolations?: { field?: string }[] }[] };
}

async function deliverFcm(env: Env, notification: Notification, device: Device): Promise<Outcome> {
  if (typeof device.pushkey !== "string" || !/^[\w:-]{20,512}$/.test(device.pushkey)) {
    return "rejected";
  }
  const account = serviceAccount(env);
  if (!account) return "sent";
  // Message de données seulement : l'app écrit elle-même la notification, et
  // pourra y mettre l'auteur et le texte. Sans message, le serveur signale
  // seulement un changement du nombre de non-lus.
  const data: Record<string, string> = { unread: String(notification.counts?.unread ?? 0) };
  if (notification.room_id) data.room_id = notification.room_id;
  if (notification.event_id) data.event_id = notification.event_id;
  const priority = notification.event_id && notification.prio !== "low" ? "HIGH" : "NORMAL";
  const body = JSON.stringify({ message: { token: device.pushkey, data, android: { priority } } });

  for (let attempt = 0; attempt < 2; attempt++) {
    let response: Response;
    try {
      const token = await accessToken(account, attempt > 0);
      if (!token) return "sent";
      response = await fetch(`https://fcm.googleapis.com/v1/projects/${account.project_id}/messages:send`, {
        method: "POST",
        headers: { authorization: `Bearer ${token}`, "content-type": "application/json" },
        body,
      });
    } catch (e) {
      console.log(`Google injoignable (${device.app_id}) : ${errorName(e)}`);
      return "retry";
    }
    if (response.ok) return "sent";
    const details = ((await response.json().catch(() => ({}))) as FcmError).error?.details ?? [];
    const code = details.find((detail) => detail.errorCode)?.errorCode ?? "";
    console.log(`FCM ${response.status} ${code} (${device.app_id})`);
    // Jeton d'accès expiré ou révoqué : un nouveau, une fois.
    if (response.status === 401 && attempt === 0) continue;
    // Jeton d'appareil périmé, invalide ou d'un autre projet Firebase.
    const badToken = details.some((detail) => detail.fieldViolations?.some(({ field }) => field === "message.token"));
    if (badToken || code === "UNREGISTERED" || code === "SENDER_ID_MISMATCH") return "rejected";
    return response.status === 429 || response.status >= 500 ? "retry" : "sent";
  }
  return "retry";
}

function serviceAccount(env: Env): ServiceAccount | null {
  try {
    const account = JSON.parse(env.FCM_SERVICE_ACCOUNT ?? "null") as Partial<ServiceAccount> | null;
    if (account?.project_id && account.client_email && account.private_key) return account as ServiceAccount;
  } catch {
    // Signalé ci-dessous.
  }
  console.log("FCM non configuré : clé du compte de service absente ou illisible");
  return null;
}

// Jeton d'accès à FCM : un JWT signé avec la clé du compte de service (RS256)
// s'échange auprès de Google contre un jeton valable une heure, gardé jusqu'à
// cinq minutes de son expiration. `null` : clé illisible ou refusée par Google.
const GOOGLE_TOKEN_URL = "https://oauth2.googleapis.com/token";
let access: { token: string; expiresAt: number; account: string } | null = null;
let accountKey: { key: CryptoKey; pem: string } | null = null;

async function accessToken(account: ServiceAccount, renew: boolean): Promise<string | null> {
  const now = Math.floor(Date.now() / 1000);
  if (!renew && access?.account === account.client_email && now < access.expiresAt - 5 * 60) {
    return access.token;
  }
  if (accountKey?.pem !== account.private_key) {
    try {
      const key = await crypto.subtle.importKey(
        "pkcs8",
        pemToDer(account.private_key),
        { name: "RSASSA-PKCS1-v1_5", hash: "SHA-256" },
        false,
        ["sign"],
      );
      accountKey = { key, pem: account.private_key };
    } catch (e) {
      console.log(`clé du compte de service illisible : ${errorName(e)}`);
      return null;
    }
  }
  const header = base64url(JSON.stringify({ alg: "RS256", typ: "JWT" }));
  const claims = base64url(
    JSON.stringify({
      iss: account.client_email,
      scope: "https://www.googleapis.com/auth/firebase.messaging",
      aud: GOOGLE_TOKEN_URL,
      iat: now,
      exp: now + 3600,
    }),
  );
  const signature = await crypto.subtle.sign(
    "RSASSA-PKCS1-v1_5",
    accountKey.key,
    new TextEncoder().encode(`${header}.${claims}`),
  );
  const response = await fetch(GOOGLE_TOKEN_URL, {
    method: "POST",
    body: new URLSearchParams({
      grant_type: "urn:ietf:params:oauth:grant-type:jwt-bearer",
      assertion: `${header}.${claims}.${base64url(new Uint8Array(signature))}`,
    }),
  });
  if (response.status === 429 || response.status >= 500) {
    console.log(`jeton d'accès FCM : Google ${response.status}`);
    throw new Error("Google indisponible");
  }
  if (!response.ok) {
    console.log(`jeton d'accès FCM refusé par Google : ${response.status}`);
    return null;
  }
  const { access_token, expires_in } = (await response.json()) as { access_token: string; expires_in: number };
  access = { token: access_token, expiresAt: now + expires_in, account: account.client_email };
  return access_token;
}

function pemToDer(pem: string): ArrayBuffer {
  const body = pem.replace(/-----[^-]+-----/g, "").replace(/\s+/g, "");
  return Uint8Array.from(atob(body), (c) => c.charCodeAt(0)).buffer;
}

function base64url(data: string | Uint8Array): string {
  const bytes = typeof data === "string" ? new TextEncoder().encode(data) : data;
  let binary = "";
  for (const byte of bytes) binary += String.fromCharCode(byte);
  return btoa(binary).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}
