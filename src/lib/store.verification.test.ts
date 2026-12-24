// « Annuler » une vérification par emojis (#1144) : une étape que le moteur avait déjà
// envoyée n’en fait pas revenir l’écran. Ici, un faux moteur.

import { afterAll, beforeAll, expect, it, vi } from "vitest";
import type { Backend, BackendEvents } from "./types";

let events: BackendEvents | null = null;
/** Fait échouer le dernier envoi de la demande. */
let failStart: (reason: string) => void = () => {};

vi.mock("./demo", () => ({
  createDemoBackend: (): Backend =>
    new Proxy(
      {
        mode: "demo",
        on: async (next: BackendEvents) => {
          events = next;
          return () => {};
        },
        sessionState: async () => ({ kind: "needsRecovery", userId: "@moi:exemple.org" }),
        roomsSnapshot: async () => ({ teams: [], channels: [], sections: [], sectionOrder: [] }),
        threadsParticipated: async () => ({ items: [], loading: false }),
        savedMessages: async () => [],
        verificationStart: () => new Promise((_, reject) => (failStart = reject)),
      } as Record<string, unknown>,
      { get: (target, name: string) => (name in target ? target[name] : async () => undefined) },
    ) as unknown as Backend,
}));

const { cancelVerification, enterDemo, getState, startVerification } = await import("./store");

beforeAll(async () => {
  vi.useFakeTimers();
  vi.stubGlobal("window", globalThis);
  vi.stubGlobal("document", { hasFocus: () => true });
  const started = enterDemo();
  await vi.advanceTimersByTimeAsync(2_000);
  await started;
});

afterAll(() => {
  vi.clearAllTimers();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

it("suit les étapes, puis les ignore une fois la vérification abandonnée", () => {
  startVerification();
  events!.verification({ stage: "accepted" });
  expect(getState().verification).toEqual({ stage: "accepted" });

  cancelVerification();
  events!.verification({ stage: "requested" });
  events!.verification({ stage: "cancelled", reason: "Trop tard" });
  expect(getState().verification).toBeNull();

  startVerification();
  expect(getState().verification).toEqual({ stage: "requested" });
});

it("ignore l’échec d’une commande arrivé après l’abandon", async () => {
  startVerification();
  failStart("Réseau coupé");
  await vi.advanceTimersByTimeAsync(0);
  expect(getState().verification).toEqual({ stage: "cancelled", reason: "Réseau coupé" });

  startVerification();
  cancelVerification();
  failStart("Réseau coupé");
  await vi.advanceTimersByTimeAsync(0);
  expect(getState().verification).toBeNull();
});
