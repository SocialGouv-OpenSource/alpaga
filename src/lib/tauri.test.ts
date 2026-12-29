// Le pont vers le moteur, pour la Synthèse (#1022) et pour les droits d'un salon ouvert (#1681) :
// les noms des commandes, de leur argument et de l'événement sont ceux du contrat. Le moteur
// s'écrit à part : un nom qui dérive ne lèverait aucune erreur de compilation, la ligne
// « Synthèse » ne s'afficherait simplement jamais.

import { beforeEach, describe, expect, it, vi } from "vitest";
import type { BackendEvents, DigestConfig, DigestState, EngineProgress } from "./types";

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

  it("assistant et réglages (#1023) : les commandes et leurs arguments, sans aucune clé", async () => {
    const backend = createTauriBackend();
    const config = { brief: "consigne" } as DigestConfig;
    expect(await backend.digestConfigure(config)).toEqual({ command: "digest_configure" });
    expect(await backend.digestRequestKey()).toEqual({ command: "digest_request_key" });
    expect(await backend.digestDisable()).toEqual({ command: "digest_disable" });
    expect(await backend.digestRoomInclude("!a:exemple.org")).toEqual({ command: "digest_room_include" });
    expect(await backend.digestRoomDismiss("!b:exemple.org")).toEqual({ command: "digest_room_dismiss" });
    expect(await backend.digestModels("https://modeles.exemple.fr", "modele")).toEqual({ command: "digest_models" });
    expect(await backend.digestPreview(config)).toEqual({ command: "digest_preview" });
    // Les noms des arguments sont ceux des commandes du moteur : la clé n'en est aucun.
    expect(bridge.calls).toEqual([
      ["digest_configure", { config }],
      ["digest_request_key", undefined],
      ["digest_disable", undefined],
      ["digest_room_include", { roomId: "!a:exemple.org" }],
      ["digest_room_dismiss", { roomId: "!b:exemple.org" }],
      ["digest_models", { baseUrl: "https://modeles.exemple.fr", model: "modele" }],
      ["digest_preview", { config }],
    ]);
  });

  it("moteur de synthèse (#1023) : iterion_state, iterion_install, et l'événement « iterion-progress »", async () => {
    const backend = createTauriBackend();
    expect(await backend.iterionState()).toEqual({ command: "iterion_state" });
    expect(await backend.iterionInstall()).toEqual({ command: "iterion_install" });
    expect(bridge.calls).toEqual([
      ["iterion_state", undefined],
      ["iterion_install", undefined],
    ]);

    const received: EngineProgress[] = [];
    const handlers = new Proxy({} as BackendEvents, {
      get: (_, name) => (name === "iterionProgress" ? (progress: EngineProgress) => received.push(progress) : () => {}),
    });
    const stop = await backend.on(handlers);
    bridge.listeners.get("iterion-progress")?.({ payload: { downloaded: 5, total: 10 } });
    expect(received).toEqual([{ downloaded: 5, total: 10 }]);
    stop();
    expect(bridge.listeners.has("iterion-progress")).toBe(false);
  });
});

describe("pont vers le moteur : droits d'un salon ouvert (#1681)", () => {
  beforeEach(() => {
    bridge.listeners.clear();
  });

  it("écoute l'événement « room-rights » et en passe le salon", async () => {
    const received: string[] = [];
    const handlers = new Proxy({} as BackendEvents, {
      get: (_, name) => (name === "rightsChanged" ? (roomId: string) => received.push(roomId) : () => {}),
    });
    const stop = await createTauriBackend().on(handlers);
    bridge.listeners.get("room-rights")?.({ payload: "!canal:exemple.org" });
    expect(received).toEqual(["!canal:exemple.org"]);
    stop();
    expect(bridge.listeners.has("room-rights")).toBe(false);
  });
});
