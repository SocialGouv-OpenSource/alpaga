// @vitest-environment jsdom
// Essai de démarrage d'une version (#816, #817), côté page : lancée pour l'essai, l'app passe
// en démo sans session, puis dit au moteur quand la liste des canaux et la conversation sont
// affichées. Hors de l'essai, le lancement est celui de tous les jours.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Backend } from "./types";

const engine = vi.hoisted(() => ({
  probing: false,
  /** Appels à `startup_probe_done` : canaux et messages affichés. */
  done: [] as [number, number][],
  /** Le moteur a-t-il été interrogé sur sa session ? */
  asked: 0,
}));

vi.mock("./links", async (original) => ({ ...(await original<typeof import("./links")>()), isTauri: () => true }));
vi.mock("./tauri", () => ({
  createTauriBackend: (): Backend =>
    new Proxy(
      {
        mode: "tauri",
        on: async () => () => {},
        sessionState: async () => {
          engine.asked++;
          return { kind: "loggedOut" };
        },
        roomsSnapshot: async () => ({ teams: [], channels: [], sections: [], sectionOrder: [] }),
      } as Record<string, unknown>,
      { get: (target, name: string) => (name in target ? target[name] : async () => undefined) },
    ) as unknown as Backend,
  startupProbe: async () => engine.probing,
  startupProbeDone: async (channels: number, messages: number) => void engine.done.push([channels, messages]),
}));

const { getState, start } = await import("./store");

/** Ce que la page affiche : des canaux dans la liste, des messages dans la conversation. */
function show(channels: number, messages: number) {
  document.body.innerHTML =
    `<nav aria-label="Canaux">${'<button class="srow"></button>'.repeat(channels)}</nav>` +
    `<main>${'<div class="msg" data-id="m"></div>'.repeat(messages)}</main>`;
}

describe("essai de démarrage (#816, #817)", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    engine.done.length = 0;
    engine.asked = 0;
    document.body.innerHTML = "";
  });

  afterEach(() => {
    vi.clearAllTimers();
    vi.useRealTimers();
  });

  it("hors de l'essai : le lancement ordinaire, avec la session du moteur", async () => {
    engine.probing = false;
    expect(await start()).toBe(false);
    expect(getState().mode).toBe("tauri");
    expect(engine.asked).toBe(1);
    show(3, 2);
    await vi.advanceTimersByTimeAsync(1_000);
    expect(engine.done).toEqual([]);
  });

  it("pendant l'essai : la démo, sans session, puis « prêt » une fois la page affichée", async () => {
    engine.probing = true;
    const started = start();
    await vi.advanceTimersByTimeAsync(2_000);
    expect(await started).toBe(true);
    expect(getState().mode).toBe("demo");
    // La session du moteur n'est pas lue : ni trousseau, ni réseau.
    expect(engine.asked).toBe(0);
    expect(getState().channels.length).toBeGreaterThan(0);

    // Rien d'affiché, ou la liste sans la conversation : pas encore prêt.
    await vi.advanceTimersByTimeAsync(1_000);
    show(3, 0);
    await vi.advanceTimersByTimeAsync(1_000);
    expect(engine.done).toEqual([]);

    // Affichée : dit une fois, avec ce qui se voit.
    show(3, 2);
    await vi.advanceTimersByTimeAsync(1_000);
    expect(engine.done).toEqual([[3, 2]]);
  });
});
