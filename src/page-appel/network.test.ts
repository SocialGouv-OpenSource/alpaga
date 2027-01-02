import { ConnectionError, MatrixError } from "matrix-js-sdk/lib/matrix";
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

/** Ce que la bibliothèque lève quand le serveur Matrix répond par cette erreur. */
const server = (status: number, errcode: string, more: object = {}) =>
  new MatrixError({ errcode, error: "refus", ...more }, status);

/** Notre clé envoyée une fois, `cause` au premier essai : combien d'essais après `ms`. */
async function tries(cause: unknown, ms: number) {
  const send = vi.fn().mockRejectedValueOnce(cause).mockResolvedValueOnce("envoyée");
  const client = { encryptAndSendToDevice: send } as unknown as Parameters<typeof insistOnKeys>[0];
  insistOnKeys(client, 1_000, 60_000);
  const sent = client.encryptAndSendToDevice("type", [], {}).then(
    () => "envoyée",
    (error: unknown) => error,
  );
  await vi.advanceTimersByTimeAsync(ms);
  return { count: send.mock.calls.length, sent };
}

it("un 429 est renvoyé après le délai que donne le serveur", async () => {
  vi.useFakeTimers();
  try {
    const limited = () => server(429, "M_LIMIT_EXCEEDED", { retry_after_ms: 5_000 });
    expect((await tries(limited(), 4_999)).count).toBe(1);
    const late = await tries(limited(), 5_000);
    expect(late.count).toBe(2);
    await expect(late.sent).resolves.toBe("envoyée");
    // Sans délai donné, l'attente ordinaire.
    expect((await tries(server(429, "M_LIMIT_EXCEEDED"), 1_000)).count).toBe(2);
  } finally {
    vi.useRealTimers();
  }
});

it("une panne du serveur (5xx) est réessayée comme une coupure", async () => {
  vi.useFakeTimers();
  try {
    const failed = await tries(server(502, "M_UNKNOWN"), 1_000);
    expect(failed.count).toBe(2);
    await expect(failed.sent).resolves.toBe("envoyée");
  } finally {
    vi.useRealTimers();
  }
});

it("un refus définitif (403) n'est pas réessayé : il est rendu à la bibliothèque", async () => {
  vi.useFakeTimers();
  try {
    const refusal = server(403, "M_FORBIDDEN");
    const refused = await tries(refusal, 60_000);
    expect(refused.count).toBe(1);
    await expect(refused.sent).resolves.toBe(refusal);
  } finally {
    vi.useRealTimers();
  }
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

/** La page devant un pilote qui dit, à chaque envoi, les appareils restés sans la clé. */
function missing(...answers: Array<Record<string, string[]>>) {
  const asked: string[][] = [];
  const transport = {
    sendComplete: (_action: string, data: { devices: Array<{ deviceId: string }> }) => {
      asked.push(data.devices.map((device) => device.deviceId));
      return Promise.resolve({ response: { failures: answers[Math.min(asked.length, answers.length) - 1] } });
    },
  };
  nameOutages({ transport } as unknown as WidgetApi);
  // Comme la bibliothèque : elle envoie, et ne lit pas la réponse.
  const send = async (_type: string, devices: Array<{ deviceId: string }>) => {
    await (transport.sendComplete as (action: string, data: object) => Promise<unknown>)("send_to_device", { devices });
  };
  const client = { encryptAndSendToDevice: send } as unknown as Parameters<typeof insistOnKeys>[0];
  insistOnKeys(client, 1);
  const devices = [
    { userId: "@camille:exemple.fr", deviceId: "A" },
    { userId: "@sacha:exemple.fr", deviceId: "B" },
    { userId: "@sacha:exemple.fr", deviceId: "C" },
  ];
  return { asked, sent: client.encryptAndSendToDevice("type", devices, {}) };
}

it("des appareils restés sans notre clé la reçoivent à nouveau, et eux seuls", async () => {
  const { asked, sent } = missing({ "@sacha:exemple.fr": ["C"] }, {});
  await sent;
  expect(asked).toEqual([["A", "B", "C"], ["C"]]);
});

it("un appareil que rien n'atteint n'est pas réessayé sans fin", async () => {
  const { asked, sent } = missing({ "@camille:exemple.fr": ["A"] });
  await expect(sent).rejects.toThrow("sans notre clé");
  expect(asked).toHaveLength(30);
});

it("un destinataire injoignable pendant deux changements de clé ne retarde pas la présence", async () => {
  vi.useFakeTimers();
  try {
    // La file du moteur : une demande à la fois, et un envoi vers l'appareil injoignable la tient six secondes.
    let queue: Promise<unknown> = Promise.resolve();
    const sent: string[] = [];
    const transport = {
      sendComplete: (action: string, data: { key?: string }) => {
        const answer = queue.then(async () => {
          if (action !== "send_to_device") return {};
          sent.push(data.key!);
          await new Promise((resolve) => setTimeout(resolve, 6_000));
          return { response: { failures: { "@b:exemple.fr": ["B"] } } };
        });
        queue = answer;
        return answer;
      },
    };
    nameOutages({ transport } as unknown as Parameters<typeof nameOutages>[0]);
    const client = {
      encryptAndSendToDevice: (_type: string, _devices: unknown, content: { media_key: { key: string } }) =>
        transport.sendComplete("send_to_device", { key: content.media_key.key }),
    } as unknown as Parameters<typeof insistOnKeys>[0];
    const leave = insistOnKeys(client);
    const share = (key: string) =>
      void client
        .encryptAndSendToDevice("type", [{ userId: "@b:exemple.fr", deviceId: "B" }], { media_key: { key } })
        .catch(() => undefined);

    // La bibliothèque repousse notre départ toutes les 3 s.
    const waits: number[] = [];
    const renewals = setInterval(() => {
      const asked = Date.now();
      void transport.sendComplete("update_delayed_event", {}).then(() => waits.push(Date.now() - asked));
    }, 3_000);

    for (const key of ["une", "deux", "trois"]) {
      share(key);
      await vi.advanceTimersByTimeAsync(10_000);
    }
    await vi.advanceTimersByTimeAsync(60_000);
    // Au plus l'envoi en cours et celui de la clé neuve devant un renouvellement.
    expect(Math.max(...waits)).toBeLessThanOrEqual(12_000);
    expect(sent.slice(-5)).toEqual(Array(5).fill("trois"));

    // Partis de l'appel, plus rien n'est renvoyé.
    leave();
    await vi.advanceTimersByTimeAsync(10_000);
    const count = sent.length;
    await vi.advanceTimersByTimeAsync(60_000);
    expect(sent.length).toBe(count);
    clearInterval(renewals);
  } finally {
    vi.useRealTimers();
  }
});

it("la même clé envoyée à un nouvel arrivant n'arrête pas les renvois en cours", async () => {
  const send = vi.fn().mockRejectedValueOnce(new ConnectionError("coupé")).mockResolvedValue("envoyée");
  const client = { encryptAndSendToDevice: send } as unknown as Parameters<typeof insistOnKeys>[0];
  insistOnKeys(client, 1);
  const content = { media_key: { key: "une" } };
  await Promise.all([
    client.encryptAndSendToDevice("type", [{ userId: "@b:exemple.fr", deviceId: "B" }], content),
    client.encryptAndSendToDevice("type", [{ userId: "@c:exemple.fr", deviceId: "C" }], content),
  ]);
  expect(send).toHaveBeenCalledTimes(3);
});
