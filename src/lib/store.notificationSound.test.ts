// Linux (#1293) : un son de bannière que la page ne joue pas va dans le journal du moteur,
// avec sa raison ; la console de la page, seule, n'y va pas.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Backend, BackendEvents } from "./types";

/** Ce que le store a branché sur le faux moteur. */
let events: BackendEvents | null = null;
/** Les raisons que le faux moteur a reçues, et son refus éventuel. */
let failures: string[] = [];
let logRefused = false;

vi.mock("./notifySound", async (importOriginal) => ({
  ...(await importOriginal<typeof import("./notifySound")>()),
  playCue: async () => {
    throw new Error("NotAllowedError: play() refusé");
  },
}));

vi.mock("./demo", () => ({
  createDemoBackend: (): Backend =>
    new Proxy(
      {
        mode: "demo",
        on: async (next: BackendEvents) => {
          events = next;
          return () => {};
        },
        sessionState: async () => ({ kind: "ready", userId: "@moi:exemple.org", displayName: "Moi", avatar: null, verified: true }),
        roomsSnapshot: async () => ({ teams: [], channels: [], sections: [], sectionOrder: [] }),
        threadsParticipated: async () => ({ items: [], loading: false }),
        savedMessages: async () => [],
        notificationSoundFailed: async (reason: string) => {
          failures.push(reason);
          if (logRefused) throw new Error("moteur injoignable");
        },
      } as Record<string, unknown>,
      { get: (target, name: string) => (name in target ? target[name] : async () => undefined) },
    ) as unknown as Backend,
}));

const { enterDemo } = await import("./store");

describe("son de bannière non joué par la page (#1293)", () => {
  let warn: ReturnType<typeof vi.spyOn>;

  beforeEach(async () => {
    vi.useFakeTimers();
    vi.stubGlobal("window", globalThis);
    vi.stubGlobal("document", { hasFocus: () => false });
    failures = [];
    logRefused = false;
    warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    const started = enterDemo();
    await vi.advanceTimersByTimeAsync(2_000);
    await started;
  });

  afterEach(() => {
    warn.mockRestore();
    vi.clearAllTimers();
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  it("le dit au moteur, avec la raison", async () => {
    events?.notificationSound({ volume: 80, custom: null });
    await vi.waitFor(() => expect(failures).toEqual(["NotAllowedError: play() refusé"]));
  });

  it("garde une trace dans la console quand le moteur ne peut pas le noter", async () => {
    logRefused = true;
    events?.notificationSound({ volume: 80, custom: null });
    await vi.waitFor(() =>
      expect(warn).toHaveBeenCalledWith("son non joué, absent du journal\u00a0:", "moteur injoignable"),
    );
  });
});
