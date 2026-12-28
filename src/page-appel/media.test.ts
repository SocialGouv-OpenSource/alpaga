import { beforeEach, expect, it, vi } from "vitest";
import { fetchSeat, joinRoom } from "./media";
import { withoutTrailingSlashes } from "./settings";

const lk = vi.hoisted(() => ({ terminated: 0, refuses: false, listeners: [] as (() => void)[] }));

vi.mock("livekit-client/e2ee-worker?worker", () => ({
  default: class {
    terminate() {
      lk.terminated++;
    }
  },
}));
vi.mock("livekit-client", () => ({
  LogLevel: { silent: 6 },
  RoomEvent: { Disconnected: "disconnected" },
  setLogLevel: () => undefined,
  Room: class {
    once(_event: string, listener: () => void) {
      lk.listeners.push(listener);
    }
    setE2EEEnabled = () => Promise.resolve();
    connect = () => (lk.refuses ? Promise.reject(new Error("injoignable")) : Promise.resolve());
    disconnect = () => Promise.resolve();
  },
}));

const seat = { url: "wss://video.exemple.fr", jwt: "un.jeton.invente" };
const join = () => joinRoom({} as Parameters<typeof joinRoom>[0], seat);

beforeEach(() => Object.assign(lk, { terminated: 0, refuses: false, listeners: [] }));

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

it("les « / » en fin d'adresse tombent, et eux seuls", () => {
  expect(withoutTrailingSlashes("https://jetons.exemple.fr///")).toBe("https://jetons.exemple.fr");
  expect(withoutTrailingSlashes("https://jetons.exemple.fr/a//b")).toBe("https://jetons.exemple.fr/a//b");
});
