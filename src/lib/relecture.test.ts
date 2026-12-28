// Relecture croisée avant la 0.4.29.
import { expect, it, vi } from "vitest";
vi.hoisted(() => {
  vi.stubGlobal("localStorage", { getItem: () => null, setItem() {}, removeItem() {} });
  vi.stubGlobal("window", globalThis);
});
const { getState, onSession, onSyncResuming, SYNC_RESUMING_DELAY } = await import("./store");
const prete = { kind: "ready", userId: "@vous:exemple.fr", displayName: "Vous", avatar: null, verified: true } as const;

it.each([["affiché", SYNC_RESUMING_DELAY], ["pas encore affiché", 0]])(
  "le bandeau de reprise, %s, ne passe pas à la session suivante",
  (_, attente) => {
    vi.useFakeTimers();
    onSession(prete);
    onSyncResuming("veille");
    vi.advanceTimersByTime(attente);
    // Le moteur arrête la tâche qui aurait dit la fin de la reprise.
    onSession({ kind: "loggedOut", error: null });
    onSession({ ...prete, userId: "@autre:exemple.fr" });
    vi.advanceTimersByTime(120_000);
    const reste = getState().syncResuming;
    onSyncResuming(null);
    vi.useRealTimers();
    expect(reste).toBeNull();
  },
);
