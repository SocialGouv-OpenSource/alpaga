// Le pont vers le moteur, pour la Synthèse (#1022) : les noms des commandes, de leur argument et
// de l'événement sont ceux du contrat. Le moteur s'écrit à part : un nom qui dérive ne lèverait
// aucune erreur de compilation, la ligne « Synthèse » ne s'afficherait simplement jamais.

import { beforeEach, describe, expect, it, vi } from "vitest";
import type { BackendEvents, DigestState } from "./types";

const bridge = vi.hoisted(() => ({
  calls: [] as Array<[string, unknown]>,
  listeners: new Map<string, (event: { payload: unknown }) => void>(),
}));

vi.mock("@tauri-apps/api/core", () => ({
  invoke: async (command: string, args?: unknown) => {
    bridge.calls.push([command, args]);
    return { command };
  },
  convertFileSrc: (path: string) => path,
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: async (name: string, handler: (event: { payload: unknown }) => void) => {
    bridge.listeners.set(name, handler);
    return () => bridge.listeners.delete(name);
  },
}));

const { createTauriBackend } = await import("./tauri");

describe("pont vers le moteur : Synthèse (#1022)", () => {
  beforeEach(() => {
    bridge.calls.length = 0;
    bridge.listeners.clear();
  });

  it("appelle digest_state, digest_seen avec `ts`, et digest_run_now", async () => {
    const backend = createTauriBackend();
    expect(await backend.digestState()).toEqual({ command: "digest_state" });
    expect(await backend.digestSeen(1234)).toEqual({ command: "digest_seen" });
    expect(await backend.digestRunNow()).toEqual({ command: "digest_run_now" });
    expect(bridge.calls).toEqual([
      ["digest_state", undefined],
      ["digest_seen", { ts: 1234 }],
      ["digest_run_now", undefined],
    ]);
  });

  it("écoute l'événement « digest » et en passe la charge", async () => {
    const received: DigestState[] = [];
    const handlers = new Proxy({} as BackendEvents, {
      get: (_, name) => (name === "digest" ? (state: DigestState) => received.push(state) : () => {}),
    });
    const stop = await createTauriBackend().on(handlers);
    const state = { enabled: true } as DigestState;
    bridge.listeners.get("digest")?.({ payload: state });
    expect(received).toEqual([state]);
    stop();
    expect(bridge.listeners.has("digest")).toBe(false);
  });
});
