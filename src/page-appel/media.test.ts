import { beforeEach, expect, it, vi } from "vitest";
import { ENCRYPTION_MS, EncryptionFailed } from "./encryption";
import { fetchSeat, joinRoom } from "./media";
import { withoutTrailingSlashes } from "./settings";

const lk = vi.hoisted(() => ({
  terminated: 0,
  refuses: false,
  listeners: [] as (() => void)[],
  /** Le fil ne répond pas à « chiffre ». */
  silent: false,
  connects: 0,
  /** Les réglages de la salle créée, et ce qu'on lui a demandé de chiffrer. */
  options: {} as Record<string, unknown>,
  asked: [] as boolean[],
  /** La réponse du fil, et sa panne. */
  confirm: () => {},
  fail: () => {},
}));

vi.mock("livekit-client/e2ee-worker?worker", () => ({
  default: class {
    addEventListener(type: string, listener: () => void) {
      if (type === "error") lk.fail = listener;
    }
    terminate() {
      lk.terminated++;
    }
  },
}));
vi.mock("livekit-client", () => ({
  LogLevel: { silent: 6 },
  RoomEvent: { Disconnected: "disconnected", ParticipantEncryptionStatusChanged: "participantEncryptionStatusChanged" },
  setLogLevel: () => undefined,
  Room: class {
    constructor(options: Record<string, unknown>) {
      lk.options = options;
    }
    once(_event: string, listener: () => void) {
      lk.listeners.push(listener);
    }
    // Comme la bibliothèque : la demande est partie quand la promesse aboutit, mais `isE2EEEnabled`
    // ne passe à vrai qu'à la réponse du fil.
    isE2EEEnabled = false;
    on(_event: string, listener: () => void) {
      lk.confirm = () => {
        this.isE2EEEnabled = true;
        listener();
      };
    }
    setE2EEEnabled = (on: boolean) => {
      lk.asked.push(on);
      if (on && !lk.silent) queueMicrotask(() => lk.confirm());
      return Promise.resolve();
    };
    connect = () => {
      lk.connects++;
      return lk.refuses ? Promise.reject(new Error("injoignable")) : Promise.resolve();
    };
    disconnect = () => Promise.resolve();
  },
}));

const seat = { url: "wss://video.exemple.fr", jwt: "un.jeton.invente" };
const join = (broken = () => {}) => joinRoom({} as Parameters<typeof joinRoom>[0], seat, broken);
const settled = () => new Promise((resolve) => setTimeout(resolve));

beforeEach(() => Object.assign(lk, { terminated: 0, refuses: false, listeners: [], silent: false, connects: 0, options: {}, asked: [] }));

it("la salle est créée avec son trousseau et son fil de chiffrement, et le chiffrement est demandé", async () => {
  const keyProvider = {} as Parameters<typeof joinRoom>[0];
  await joinRoom(keyProvider, seat, () => {});
  expect(lk.options.e2ee).toEqual({ keyProvider, worker: expect.objectContaining({}) });
  expect((lk.options.e2ee as { worker?: unknown }).worker).toBeDefined();
  // `encryption` chiffrerait aussi les données, ce que les autres clients ne liraient pas (MSC4195).
  expect(lk.options.encryption).toBeUndefined();
  expect(lk.asked).toEqual([true]);
});

it("le fil de chiffrement s'arrête avec la salle", async () => {
  await join();
  expect(lk.terminated).toBe(0);
  lk.listeners.forEach((listener) => listener());
  expect(lk.terminated).toBe(1);
});

it("une connexion ratée ne laisse pas de fil derrière elle", async () => {
  lk.refuses = true;
  await expect(join()).rejects.toThrow("injoignable");
  expect(lk.terminated).toBe(1);
});

it("rien n'est connecté avant que le fil ait dit qu'il chiffre", async () => {
  lk.silent = true;
  const joining = join();
  await settled();
  expect(lk.connects).toBe(0);
  lk.confirm();
  await joining;
  expect(lk.connects).toBe(1);
});

it("un fil qui ne répond pas : au bout du délai, l'entrée est refusée, sans connexion", async () => {
  vi.useFakeTimers();
  lk.silent = true;
  let failed: unknown;
  void join().catch((error: unknown) => (failed = error));
  await vi.advanceTimersByTimeAsync(ENCRYPTION_MS - 1);
  expect(failed).toBeUndefined();
  await vi.advanceTimersByTimeAsync(1);
  expect(failed).toBeInstanceOf(EncryptionFailed);
  expect([lk.connects, lk.terminated]).toEqual([0, 1]);
  vi.useRealTimers();
});

it("un fil dont le fichier ne se charge pas : refusé sans attendre le délai, sans connexion", async () => {
  lk.silent = true;
  const joining = join();
  await settled();
  lk.fail();
  await expect(joining).rejects.toBeInstanceOf(EncryptionFailed);
  expect([lk.connects, lk.terminated]).toEqual([0, 1]);
});

it("un fil qui tombe après l'entrée le dit à l'appel", async () => {
  const broken = vi.fn();
  await join(broken);
  expect(broken).not.toHaveBeenCalled();
  lk.fail();
  await settled();
  expect(broken).toHaveBeenCalledTimes(1);
});

it("un service d'appel muet ne retient pas la page", async () => {
  vi.useFakeTimers();
  // Comme `fetch` : la promesse n'échoue que si on l'abandonne.
  vi.stubGlobal(
    "fetch",
    (_url: string, { signal }: RequestInit) =>
      new Promise((_resolve, reject) => signal?.addEventListener("abort", () => reject(new Error("abandon")))),
  );
  const client = { getOpenIdToken: () => Promise.resolve({} as never) };
  const settings = { room: "!salon:exemple.fr", device: "ICI" } as Parameters<typeof fetchSeat>[2];
  let failed = "";
  void fetchSeat(client, "https://jetons.exemple.fr", settings).catch((error: Error) => (failed = error.message));
  await vi.advanceTimersByTimeAsync(15_000);
  expect(failed).toBe("abandon");
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

it("la demande au service d'appel ne suit aucun renvoi : il redonnerait le jeton à une autre adresse", async () => {
  const asked: RequestInit[] = [];
  vi.stubGlobal("fetch", (_url: string, init: RequestInit) => {
    asked.push(init);
    return Promise.resolve({ ok: true, json: () => Promise.resolve({ url: seat.url, jwt: seat.jwt }) });
  });
  const client = { getOpenIdToken: () => Promise.resolve({} as never) };
  const settings = { room: "!salon:exemple.fr", device: "ICI" } as Parameters<typeof fetchSeat>[2];
  await expect(fetchSeat(client, "https://jetons.exemple.fr", settings)).resolves.toEqual(seat);
  expect(asked.map((init) => init.redirect)).toEqual(["error"]);
  vi.unstubAllGlobals();
});

it("les « / » en fin d'adresse tombent, et eux seuls", () => {
  expect(withoutTrailingSlashes("https://jetons.exemple.fr///")).toBe("https://jetons.exemple.fr");
  expect(withoutTrailingSlashes("https://jetons.exemple.fr/a//b")).toBe("https://jetons.exemple.fr/a//b");
});
