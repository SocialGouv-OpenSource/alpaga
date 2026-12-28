import { beforeEach, expect, it, vi } from "vitest";
import { joinRoom } from "./media";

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
