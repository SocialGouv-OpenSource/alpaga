// Une requête perdue n'est pas un refus, et un refus n'est pas une requête perdue.
//
// Le moteur rend à la page ce que répond le serveur Matrix. Quand le serveur n'a rien répondu, son
// erreur n'a pas de « matrix_api_error », et matrix-js-sdk ne la reconnaît pas : une seule arrête
// la présence dans l'appel, et le serveur nous en retire peu après. Ici, elle prend le type que
// la bibliothèque réessaie d'elle-même, `ConnectionError`.
//
// Les refus d'Alpaga (`appel.rs` : un envoi qu'il ne veut pas faire ou ne sait pas lire) n'ont
// pas non plus de « matrix_api_error ». Eux ne se réessaient pas : ils commencent tous par
// « Alpaga », et un essai le vérifie. Ses attentes (présences qu'il n'a pas pu lire, demande
// encore sans réponse) ne commencent pas ainsi : elles se réessaient comme une coupure, et
// `call.ts` borne ce que cela dure.

import { ConnectionError, MatrixError, safeGetRetryAfterMs, type MatrixClient } from "matrix-js-sdk/lib/matrix";
import { WidgetApiResponseError, type WidgetApi } from "matrix-widget-api";

/** Le début de tous les refus du moteur. */
const ENGINE = "Alpaga ";

/** Le refus qui dit que l'appel est terminé (`appel.rs`, `OVER`). */
export const OVER = "Alpaga n’entre pas dans un appel terminé.";

/** Ce que le moteur a répondu en refusant, si cette erreur est un refus de sa part. */
export function refusalOf(error: unknown): string | undefined {
  for (let current = error; current instanceof Error; current = (current as { cause?: unknown }).cause) {
    if (current instanceof WidgetApiResponseError && !current.data.matrix_api_error && current.message.startsWith(ENGINE)) {
      return current.message;
    }
  }
  return undefined;
}

/**
 * Des appareils n'ont pas eu notre clé : le pilote le dit dans une réponse réussie, sous
 * `failures`, que matrix-js-sdk ne lit pas.
 */
class Missed extends Error {
  constructor(readonly devices: Record<string, string[]>) {
    super("des appareils sont restés sans notre clé");
  }
}

/** La réponse à un envoi aux appareils, rendue en erreur s'il en a manqué. */
function complete(action: unknown, answer: unknown): unknown {
  const missed = (answer as { response?: { failures?: Record<string, string[]> } } | undefined)?.response?.failures;
  if (action === "send_to_device" && missed && Object.values(missed).some((devices) => devices.length)) {
    throw new Missed(missed);
  }
  return answer;
}

/** À faire avant la première demande : toutes passent par là, présence, départ programmé et clés. */
export function nameOutages(widget: WidgetApi): void {
  const { transport } = widget;
  const ask = transport.sendComplete.bind(transport);
  transport.sendComplete = ((action, data) =>
    ask(action, data).then(
      (answer) => complete(action, answer),
      (cause: unknown) => {
        const answered = !(cause instanceof WidgetApiResponseError) || cause.data.matrix_api_error;
        if (answered || refusalOf(cause)) throw cause;
        throw new ConnectionError("le serveur Matrix n'a pas répondu", cause as Error);
      },
    )) as typeof transport.sendComplete;
}

/** Trente essais : au-delà, le serveur nous a retirés de l'appel, et d'autres clés partiront. */
const KEY_TRIES = 30;
/** Ce qu'on attend d'un envoi avant de laisser la bibliothèque passer à la nouvelle clé. */
const KEY_WAIT_MS = 1_500;

/**
 * Ce qu'on attend avant de renvoyer après cet échec : après une coupure ou une panne du
 * serveur (5xx), `pause` ; après un 429, le délai qu'il donne. Rien : l'échec est définitif.
 */
function retryAfter(cause: unknown, pause: number): number | undefined {
  if (cause instanceof ConnectionError) return pause;
  if (!(cause instanceof MatrixError)) return undefined;
  if (cause.httpStatus === 429) return safeGetRetryAfterMs(cause, pause);
  return (cause.httpStatus ?? 0) >= 500 ? pause : undefined;
}

/**
 * L'envoi de notre clé, réessayé. matrix-js-sdk note l'échec et continue : l'autre ne nous
 * verrait ni ne nous entendrait, sans que rien le dise. Des appareils manqués parmi d'autres
 * sont réessayés seuls.
 *
 * La bibliothèque ne chiffre avec une nouvelle clé qu'une fois son envoi rendu. Au-delà de
 * `patience`, il est rendu quand même et les essais continuent derrière : sinon une personne
 * partie pourrait nous entendre aussi longtemps qu'ils durent.
 *
 * Seule la dernière clé est renvoyée : la file du moteur est en série, et notre présence y passe
 * aussi. Rend de quoi tout arrêter quand on quitte l'appel.
 */
export function insistOnKeys(
  client: Pick<MatrixClient, "encryptAndSendToDevice">,
  pause = 1_000,
  patience = KEY_WAIT_MS,
): () => void {
  const send = client.encryptAndSendToDevice.bind(client);
  // La clé en cours. La même, envoyée aussi à un nouvel arrivant, ne la remplace pas.
  let current: { key?: string } = {};
  const insist = async ([type, devices, payload]: Parameters<typeof send>) => {
    const { key } = (payload as { media_key?: { key?: string } }).media_key ?? {};
    if (key !== current.key) current = { key };
    const wanted = current;
    let left = devices;
    for (let attempt = 1; ; attempt++) {
      try {
        return await send(type, left, payload);
      } catch (cause) {
        if (cause instanceof Missed) left = left.filter((to) => cause.devices[to.userId]?.includes(to.deviceId));
        const wait = cause instanceof Missed ? pause : retryAfter(cause, pause);
        if (wait === undefined || attempt === KEY_TRIES) throw cause;
        await new Promise((resolve) => setTimeout(resolve, wait));
        if (wanted !== current) return;
      }
    }
  };
  client.encryptAndSendToDevice = (...request) => {
    let timer: ReturnType<typeof setTimeout> | undefined;
    const given = new Promise<void>((resolve) => (timer = setTimeout(resolve, patience)));
    // Un refus définitif arrivé à temps est rendu à la bibliothèque. matrix-js-sdk 45.4.0
    // (`ToDeviceKeyTransport`) le note et continue : la nouvelle clé sert alors sans que les
    // destinataires l'aient, et ne leur est pas renvoyée avant la suivante.
    return Promise.race([insist(request), given]).finally(() => clearTimeout(timer)) as ReturnType<typeof send>;
  };
  return () => {
    current = {};
  };
}
