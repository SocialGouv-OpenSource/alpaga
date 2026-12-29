import { ConnectionError } from "matrix-js-sdk/lib/matrix";
import { WidgetApiResponseError, type WidgetApi } from "matrix-widget-api";
import { expect, it, vi } from "vitest";
import engine from "../../src-tauri/src/appel.rs?raw";
import { insistOnKeys, nameOutages, refusalOf, OVER } from "./network";

/** Ce que la bibliothèque des widgets lève quand le moteur répond par une erreur. */
const answer = (message: string, matrix?: object) =>
  new WidgetApiResponseError(message, { matrix_api_error: matrix as never });

/** Un pilote qui échoue toujours de la même façon, derrière le filtre de la page. */
function failing(cause: unknown) {
  const transport = { sendComplete: () => Promise.reject(cause) };
  nameOutages({ transport } as unknown as WidgetApi);
  return (transport.sendComplete as () => Promise<unknown>)();
}

it("une requête sans réponse du serveur devient une coupure, que la bibliothèque réessaie", async () => {
  await expect(failing(answer("error sending request"))).rejects.toBeInstanceOf(ConnectionError);
});

it("une réponse du serveur reste ce qu'elle est", async () => {
  const forbidden = answer("interdit", { http_status: 403 });
  await expect(failing(forbidden)).rejects.toBe(forbidden);
});

it("un refus d'Alpaga n'est pas une coupure : il ne se réessaie pas", async () => {
  const refused = answer("Alpaga ne sait pas lire cet envoi.");
  await expect(failing(refused)).rejects.toBe(refused);
  expect(refusalOf(Object.assign(new Error("présence arrêtée"), { cause: refused }))).toBe(refused.message);
  expect(refusalOf(answer("error sending request"))).toBeUndefined();
});

it("tous les refus du moteur commencent comme la page les reconnaît", () => {
  const said = [...engine.matchAll(/(?:Gate::Refuse|Err)\("([^"]+)"\)/g)].map(([, message]) => message);
  expect(said.length, "refus introuvables dans appel.rs").toBeGreaterThanOrEqual(3);
  expect(said.filter((message) => !message.startsWith("Alpaga "))).toEqual([]);
});

it("la page reconnaît le refus d'un appel terminé à la phrase du moteur", () => {
  expect(engine).toContain(`const OVER: &str = "${OVER}";`);
});

it("les attentes du moteur, présences illisibles ou demande sans réponse, se réessaient", async () => {
  const waits = [...engine.matchAll(/^const (?:UNREAD|WAITING): &str = "([^"]+)";/gm)].map(([, message]) => message);
  expect(waits, "attentes introuvables dans appel.rs").toHaveLength(2);
  for (const said of waits) await expect(failing(answer(said))).rejects.toBeInstanceOf(ConnectionError);
});

it("notre clé est renvoyée tant que la coupure dure, pas après un refus", async () => {
  const send = vi.fn().mockRejectedValueOnce(new ConnectionError("coupé")).mockResolvedValueOnce("envoyée");
  const client = { encryptAndSendToDevice: send };
  insistOnKeys(client, 1);
  await expect(client.encryptAndSendToDevice("type", [], {})).resolves.toBe("envoyée");
  expect(send).toHaveBeenCalledTimes(2);

  const refused = vi.fn().mockRejectedValue(new Error("interdit"));
  const other = { encryptAndSendToDevice: refused };
  insistOnKeys(other, 1);
  await expect(other.encryptAndSendToDevice("type", [], {})).rejects.toThrow("interdit");
  expect(refused).toHaveBeenCalledTimes(1);
});

it("la nouvelle clé n'attend pas la fin des essais : ils continuent derrière", async () => {
  vi.useFakeTimers();
  try {
    let reached = false;
    const send = vi.fn(() => (reached ? Promise.resolve("envoyée") : Promise.reject(new ConnectionError("coupé"))));
    const client = { encryptAndSendToDevice: send } as unknown as Parameters<typeof insistOnKeys>[0];
    insistOnKeys(client);
    let done = false;
    void client.encryptAndSendToDevice("type", [], {}).then(() => (done = true));
    // La bibliothèque ne prend la nouvelle clé qu'une fois l'envoi rendu : une personne partie
    // ne doit pas nous entendre pendant les trente essais.
    await vi.advanceTimersByTimeAsync(2_000);
    expect(done).toBe(true);
    const tried = send.mock.calls.length;
    await vi.advanceTimersByTimeAsync(3_000);
    expect(send.mock.calls.length).toBeGreaterThan(tried);
    reached = true;
    await vi.advanceTimersByTimeAsync(60_000);
    const last = send.mock.calls.length;
    await vi.advanceTimersByTimeAsync(60_000);
    expect(send.mock.calls.length).toBe(last);
  } finally {
    vi.useRealTimers();
  }
});
