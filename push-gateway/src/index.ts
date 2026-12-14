// Passerelle de notifications push d'Alpaga (Cloudflare Worker).
//
// Les serveurs Tchap appellent `POST /_matrix/push/v1/notify` (API « Push
// Gateway » de Matrix) pour chaque message qui concerne une personne abonnée.
// La passerelle réveille alors le téléphone par Apple (APNs).
//
// Les abonnements sont au format `event_id_only` : le serveur n'envoie que les
// identifiants du salon et du message et le nombre de non-lus, jamais le texte
// ni l'auteur. La notification dit donc seulement « Nouveau message ». Un
// abonnement qui enverrait le texte ou l'auteur est refusé.

interface Env {
  /** Clé APNs (contenu du fichier .p8), secret : `wrangler secret put APNS_KEY`. */
  APNS_KEY: string;
  /** Identifiant de la clé APNs (Key ID, 10 caractères). */
  APNS_KEY_ID: string;
  /** Équipe Apple qui publie l'app. */
  APNS_TEAM_ID: string;
  /** Identifiant de l'app iOS (bundle id). */
  APNS_TOPIC: string;
  /** Limite de débit par appareil (`[[ratelimits]]` de wrangler.toml). */
  PAR_APPAREIL?: RateLimit;
}

/** Liaison de limitation de débit des Workers. */
interface RateLimit {
  limit(options: { key: string }): Promise<{ success: boolean }>;
}

/** Applications servies, par identifiant de pusher : serveur d'Apple à joindre. */
const APPS = new Map([
  // TestFlight et App Store.
  ["fr.gouv.social.alpaga.ios", "api.push.apple.com"],
  // App installée depuis Xcode.
  ["fr.gouv.social.alpaga.ios.dev", "api.sandbox.push.apple.com"],
]);

/** Corps le plus grand accepté : une notification `event_id_only` fait moins d'un Kio. */
const MAX_BODY = 8 * 1024;
/** Appareils par notification : Synapse n'en met qu'un. */
const MAX_DEVICES = 5;
/** Plus grand nombre de non-lus accepté pour la pastille. */
const MAX_UNREAD = 1_000_000;
/** Identifiants Matrix : 255 caractères au plus, sans espace. */
const ROOM_ID = /^![\x21-\x7e]{1,254}$/;
const EVENT_ID = /^\$[\x21-\x7e]{1,254}$/;

interface Device {
  app_id: string;
  pushkey: string;
  tweaks?: { sound?: string };
}

/** Notification telle que le serveur l'envoie : rien n'y est sûr avant contrôle. */
interface Notification {
  event_id?: unknown;
  room_id?: unknown;
  prio?: unknown;
  counts?: { unread?: unknown } | null;
  devices: unknown[];
  // Présents seulement hors du format `event_id_only`.
  content?: unknown;
  sender?: unknown;
}

/** Ce qui part chez Apple, une fois contrôlé. */
interface Message {
  room_id?: string;
  event_id?: string;
  unread: number;
  low: boolean;
}

/** Résultat d'un envoi : remis, abandonné (limite de débit), jeton à oublier, ou échec passager. */
type Outcome = "sent" | "dropped" | "rejected" | "retry";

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
    // Un serveur Matrix envoie du JSON : le reste est refusé sans lire le corps.
    if (!/^application\/json\s*(;|$)/i.test(request.headers.get("content-type") ?? "")) {
      return error(415, "M_NOT_JSON", "Notification attendue en JSON.");
    }
    const body = await readBody(request, MAX_BODY);
    if (body === null) {
      return error(413, "M_TOO_LARGE", "Notification trop grande.");
    }
    let notification: Notification;
    try {
      notification = (JSON.parse(body) as { notification: Notification }).notification;
      if (!Array.isArray(notification?.devices)) throw new Error("devices");
    } catch {
      return error(400, "M_BAD_JSON", "Notification illisible.");
    }
    if (notification.devices.length === 0 || notification.devices.length > MAX_DEVICES) {
      return error(400, "M_BAD_JSON", "Nombre d'appareils invalide.");
    }
    // Abonnement au format complet : le texte et l'auteur sortiraient de Tchap.
    // Le serveur supprime les abonnements refusés. Les mises à jour de la
    // pastille portent un `sender` vide : elles passent.
    const sender = notification.sender;
    if ((notification.content ?? null) !== null || (typeof sender === "string" && sender !== "")) {
      console.log("Notification refusée : contenu complet au lieu de event_id_only");
      return Response.json({ rejected: notification.devices.flatMap(pushkeyOf) });
    }
    const checked = toMessage(notification);
    if (!checked) {
      return error(400, "M_BAD_JSON", "Notification illisible.");
    }

    const outcomes = await Promise.all(
      notification.devices.map(async (device) => ({ device, outcome: await deliver(env, checked, device) })),
    );
    // Échec passager : le serveur renverra la notification plus tard.
    if (outcomes.some(({ outcome }) => outcome === "retry")) {
      return error(502, "M_UNKNOWN", "Apple n'a pas pu être joint, réessayez.");
    }
    // Jetons refusés par Apple, ou appareils invalides : le serveur supprime ces abonnements.
    const rejected = outcomes.filter(({ outcome }) => outcome === "rejected").flatMap(({ device }) => pushkeyOf(device));
    return Response.json({ rejected });
  },
};

function error(status: number, errcode: string, message: string): Response {
  return Response.json({ errcode, error: message }, { status });
}

/** Lit le corps, ou null s'il dépasse `max` octets, sans lire au-delà. */
async function readBody(request: Request, max: number): Promise<string | null> {
  if (Number(request.headers.get("content-length")) > max) return null;
  if (!request.body) return "";
  const reader = request.body.getReader();
  const chunks: Uint8Array[] = [];
  let size = 0;
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    size += value.byteLength;
    if (size > max) {
      await reader.cancel();
      return null;
    }
    chunks.push(value);
  }
  const bytes = new Uint8Array(size);
  let offset = 0;
  for (const chunk of chunks) {
    bytes.set(chunk, offset);
    offset += chunk.byteLength;
  }
  return new TextDecoder().decode(bytes);
}

/** Contrôle la forme et la taille de ce qui partira chez Apple ; null si la notification est mal formée. */
function toMessage(notification: Notification): Message | null {
  const absent = (value: unknown) => value === undefined || value === null || value === "";
  const { room_id, event_id } = notification;
  if (!absent(room_id) && !(typeof room_id === "string" && ROOM_ID.test(room_id))) return null;
  if (!absent(event_id) && !(typeof event_id === "string" && EVENT_ID.test(event_id))) return null;
  const counts = notification.counts ?? {};
  const unread = typeof counts === "object" ? (counts.unread ?? 0) : null;
  if (typeof unread !== "number" || !Number.isSafeInteger(unread) || unread < 0 || unread > MAX_UNREAD) return null;
  return {
    room_id: absent(room_id) ? undefined : (room_id as string),
    event_id: absent(event_id) ? undefined : (event_id as string),
    unread,
    low: notification.prio === "low",
  };
}

/** Le jeton d'un appareil de la notification, s'il en a un, pour la liste `rejected`. */
function pushkeyOf(device: unknown): string[] {
  const pushkey = typeof device === "object" && device !== null ? (device as Partial<Device>).pushkey : undefined;
  return typeof pushkey === "string" ? [pushkey] : [];
}

/**
 * Pour le journal : le type d'une erreur, sans son message, qui peut citer
 * l'adresse appelée, `/3/device/<jeton>`, donc le jeton de l'appareil.
 */
function errorName(e: unknown): string {
  return e instanceof Error ? e.name : typeof e;
}

async function deliver(env: Env, message: Message, device: unknown): Promise<Outcome> {
  const { app_id, pushkey, tweaks } = (typeof device === "object" && device !== null ? device : {}) as Partial<Device>;
  const host = typeof app_id === "string" ? APPS.get(app_id) : undefined;
  if (!host || typeof pushkey !== "string" || !/^[0-9a-f]{16,200}$/i.test(pushkey)) {
    return "rejected";
  }
  // Débit par appareil : au-delà de la limite, la notification est abandonnée
  // sans appel à Apple. Le serveur ne la renvoie pas : elle ne dit que
  // « Nouveau message », et la suivante passera.
  if (env.PAR_APPAREIL && !(await env.PAR_APPAREIL.limit({ key: pushkey })).success) {
    console.log(`Limite de débit atteinte (${app_id})`);
    return "dropped";
  }
  // Sans message, le serveur signale seulement un changement du nombre de non-lus.
  const payload = message.event_id
    ? {
        aps: {
          alert: { body: "Nouveau message" },
          badge: message.unread,
          ...(tweaks?.sound ? { sound: "default" } : {}),
          "thread-id": message.room_id,
          // Pour une future extension qui affichera l'auteur et le texte.
          "mutable-content": 1,
        },
        room_id: message.room_id,
        event_id: message.event_id,
      }
    : { aps: { badge: message.unread } };
  const priority = message.event_id && !message.low ? "10" : "5";

  for (let attempt = 0; attempt < 2; attempt++) {
    let response: Response;
    try {
      response = await fetch(`https://${host}/3/device/${pushkey}`, {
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
      console.log(`APNs injoignable (${app_id}) : ${errorName(e)}`);
      return "retry";
    }
    if (response.ok) return "sent";
    const reason = ((await response.json().catch(() => ({}))) as { reason?: string }).reason ?? "";
    console.log(`APNs ${response.status} ${reason} (${app_id})`);
    // Jeton d'authentification expiré ou refusé : un nouveau, une fois. Pas sur
    // TooManyProviderTokenUpdates : en refaire un aggraverait le refus.
    if (
      response.status === 403 &&
      attempt === 0 &&
      (reason === "ExpiredProviderToken" || reason === "InvalidProviderToken")
    ) {
      continue;
    }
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
