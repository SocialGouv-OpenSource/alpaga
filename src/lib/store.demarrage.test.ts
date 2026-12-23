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
  /** Le moteur attend, après plusieurs ouvertures mal finies. */
  held: false,
  /** Appels à `startup_open`, avec le nombre de lectures de la session à ce moment. */
  opened: [] as number[],
  openFails: false,
  /** La recherche de mise à jour échoue. */
  offline: false,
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
        updateCheck: async () => {
          if (engine.offline) throw new Error("hors ligne");
          return null;
        },
        roomsSnapshot: async () => ({ teams: [], channels: [], sections: [], sectionOrder: [] }),
      } as Record<string, unknown>,
      { get: (target, name: string) => (name in target ? target[name] : async () => undefined) },
    ) as unknown as Backend,
  startupHeld: async () => engine.held,
  startupOpen: async () => {
    if (engine.openFails) throw new Error("refusé");
    engine.opened.push(engine.asked);
  },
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

describe("plusieurs ouvertures mal finies de suite (#1186)", () => {
  let store: typeof import("./store");

  beforeEach(async () => {
    // Un store neuf : l'essai précédent est passé en démo.
    vi.resetModules();
    store = await import("./store");
    vi.useFakeTimers();
    Object.assign(engine, { probing: false, held: true, asked: 0, opened: [], openFails: false, offline: false });
  });

  afterEach(() => {
    engine.held = false;
    vi.clearAllTimers();
    vi.useRealTimers();
  });

  it("le moteur attend : la session n'est pas lue", async () => {
    expect(await store.start()).toBe(false);
    expect(store.getState().held).toBe(true);
    expect(engine.asked).toBe(0);
    expect(engine.opened).toEqual([]);
  });

  it("« Ouvrir quand même » : la page écoute, puis le moteur part, une seule fois", async () => {
    await store.start();
    await Promise.all([store.openAnyway(), store.openAnyway()]);
    expect(store.getState().held).toBe(false);
    // La session a été lue une fois avant le départ du moteur.
    expect(engine.opened).toEqual([1]);
  });

  it("le moteur ne part pas : l'écran revient", async () => {
    await store.start();
    engine.openFails = true;
    await store.openAnyway();
    expect(store.getState().held).toBe(true);
  });

  it("pas d'ouverture pendant l'installation d'une mise à jour", async () => {
    await store.start();
    store.setState({ update: { kind: "installing", version: "9.9.0", percent: 10 } });
    await store.openAnyway();
    expect(store.getState().held).toBe(true);
    expect(engine.opened).toEqual([]);
  });

  it("la recherche de mise à jour du lancement se montre, avec son échec", async () => {
    await store.start();
    engine.offline = true;
    store.startUpdateChecks();
    expect(store.getState().update.kind).toBe("checking");
    await vi.advanceTimersByTimeAsync(0);
    expect(store.getState().update).toMatchObject({ kind: "failed", version: null });
    engine.offline = false;
    await store.checkForUpdate(true);
    expect(store.getState().update.kind).toBe("current");
  });
});
