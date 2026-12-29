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

/** À faire avant la première demande : toutes passent par là, présence, départ programmé et clés. */
export function nameOutages(widget: WidgetApi): void {
  const { transport } = widget;
  const ask = transport.sendComplete.bind(transport);
  transport.sendComplete = ((action, data) =>
    ask(action, data).catch((cause: unknown) => {
      const answered = !(cause instanceof WidgetApiResponseError) || cause.data.matrix_api_error;
      if (answered || refusalOf(cause)) throw cause;
      throw new ConnectionError("le serveur Matrix n'a pas répondu", cause as Error);
    })) as typeof transport.sendComplete;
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
 * verrait ni ne nous entendrait, sans que rien le dise.
 *
 * La bibliothèque ne chiffre avec une nouvelle clé qu'une fois son envoi rendu. Au-delà de
 * `patience`, il est rendu quand même et les essais continuent derrière : sinon une personne
 * partie pourrait nous entendre aussi longtemps qu'ils durent.
 */
export function insistOnKeys(
  client: Pick<MatrixClient, "encryptAndSendToDevice">,
  pause = 1_000,
  patience = KEY_WAIT_MS,
): void {
  const send = client.encryptAndSendToDevice.bind(client);
  const insist = async (request: Parameters<typeof send>) => {
    for (let attempt = 1; ; attempt++) {
      try {
        return await send(...request);
      } catch (cause) {
        const wait = retryAfter(cause, pause);
        if (wait === undefined || attempt === KEY_TRIES) throw cause;
        await new Promise((resolve) => setTimeout(resolve, wait));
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
}
