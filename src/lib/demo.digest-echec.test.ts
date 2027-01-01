// @vitest-environment jsdom
// La démo `?synthese-erreur` (#1022, #1023) tient ce que tient le moteur quand une exécution
// échoue : « Actualiser » n'est pas refusé, il rend l'état, où l'échec est noté (`lastRun.error`).

import { describe, expect, it, vi } from "vitest";
import type { BackendEvents, DigestState } from "./types";

vi.hoisted(() => {
  window.history.replaceState(null, "", "/?synthese-erreur");
});

const { createDemoBackend } = await import("./demo");

describe("démo ?synthese-erreur", () => {
  it("« Actualiser » en échec rend l'état avec l'échec noté, au lieu de refuser", async () => {
    vi.useFakeTimers({ toFake: ["setTimeout"] });
    const backend = createDemoBackend();
    const seen: DigestState[] = [];
    await backend.on(
      new Proxy({} as BackendEvents, {
        get: (_, name) => (name === "digest" ? (state: DigestState) => seen.push(state) : () => {}),
      }),
    );
    const before = await backend.digestState();
    const run = backend.digestRunNow();
    await vi.advanceTimersByTimeAsync(1_000);
    const after = await run;
    vi.useRealTimers();

    expect(after.running).toBe(false);
    expect(after.lastRun).toMatchObject({ error: "le service de synthèse a refusé la demande.", found: false });
    expect(after.lastRun?.ts).toBeGreaterThan(before.lastRun?.ts ?? 0);
    expect(after.entries).toEqual(before.entries);
    expect(seen.map((state) => state.running)).toEqual([true, false]);
    expect(seen[1]).toEqual(after);
  });
});
