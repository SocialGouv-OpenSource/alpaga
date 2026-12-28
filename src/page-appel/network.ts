// Une requête perdue n'est pas un refus, et un refus n'est pas une requête perdue.
//
// Le moteur rend à la page ce que répond le serveur Matrix. Quand le serveur n'a rien répondu, son
// erreur n'a pas de « matrix_api_error », et matrix-js-sdk ne la reconnaît pas : une seule arrête
// la présence dans l'appel, et le serveur nous en retire peu après. Ici, elle prend le type que
// la bibliothèque réessaie d'elle-même, `ConnectionError`.
//
// Les refus d'Alpaga (`appel.rs`, une entrée qui lancerait un appel ou qu'il n'a pas pu
// vérifier) n'ont pas non plus de « matrix_api_error ». Eux ne se réessaient pas : ils
// commencent tous par « Alpaga », et un essai le vérifie.

import { ConnectionError, type MatrixClient } from "matrix-js-sdk/lib/matrix";
import { WidgetApiResponseError, type WidgetApi } from "matrix-widget-api";

/** Le début de tous les refus du moteur. */
const ENGINE = "Alpaga ";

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

/**
 * L'envoi de notre clé, réessayé. matrix-js-sdk note l'échec et continue : l'autre ne nous
 * verrait ni ne nous entendrait, sans que rien le dise.
 */
export function insistOnKeys(client: Pick<MatrixClient, "encryptAndSendToDevice">, pause = 1_000): void {
  const send = client.encryptAndSendToDevice.bind(client);
  client.encryptAndSendToDevice = async (...request) => {
    for (let attempt = 1; ; attempt++) {
      try {
        return await send(...request);
      } catch (cause) {
        if (!(cause instanceof ConnectionError) || attempt === KEY_TRIES) throw cause;
        await new Promise((resolve) => setTimeout(resolve, pause));
      }
    }
  };
}
