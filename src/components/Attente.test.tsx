// @vitest-environment jsdom
// L'écran d'attente du lancement, bureau et téléphone, quand le serveur est en panne (#1544).
// Ce qui le garde affiché, une session pas encore vérifiée, est essayé côté moteur
// (`panne_tests.rs`).

import { act, type ComponentType } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Backend } from "../lib/types";

vi.mock("../lib/links", async (original) => ({
  ...(await original<typeof import("../lib/links")>()),
  isTauri: () => true,
}));
vi.mock("../lib/tauri", () => ({
  createTauriBackend: (): Backend =>
    new Proxy({ mode: "tauri" } as Record<string, unknown>, {
      get: (target, name: string) => (name in target ? target[name] : async () => undefined),
    }) as unknown as Backend,
}));
// jsdom n'a pas de mise en page : l'app demande la taille de la fenêtre et les réglages du système.
window.matchMedia ??= ((media: string) => ({
  media,
  matches: false,
  addEventListener() {},
  removeEventListener() {},
})) as unknown as typeof window.matchMedia;

const { default: App } = await import("../App");
const { default: MobileApp } = await import("../mobile/MobileApp");
const { onSyncStatus, setState, SYNC_DOWN_DELAY } = await import("../lib/store");

const PANNE = "Le serveur Tchap ne répond pas. Alpaga réessaie de lui-même et s’ouvrira à son retour.";
let root: Root;
const annonce = () => document.querySelector('[role="status"]');

describe.each<[string, ComponentType]>([
  ["bureau", App],
  ["téléphone", MobileApp],
])("lancement pendant une panne du serveur, %s (#1544)", (_, Ecran) => {
  beforeEach(async () => {
    (globalThis as Record<string, unknown>).IS_REACT_ACT_ENVIRONMENT = true;
    vi.useFakeTimers();
    document.body.innerHTML = "<div></div>";
    root = createRoot(document.body.firstElementChild!);
    await act(async () => root.render(<Ecran />));
    await act(async () => setState({ session: { kind: "syncing", userId: "@moi:exemple.fr" } }));
  });
  afterEach(async () => {
    await act(async () => root.unmount());
    onSyncStatus(true);
    vi.useRealTimers();
  });

  it("une panne qui dure se dit, à l'écran et au lecteur d'écran, et part au retour", async () => {
    expect(document.body.textContent).toContain("Synchronisation de vos salons…");
    // La zone d'annonce est là avant son texte.
    const zone = annonce();
    expect(zone).not.toBeNull();
    expect(document.body.textContent).not.toContain(PANNE);

    onSyncStatus(false);
    await act(async () => vi.advanceTimersByTime(SYNC_DOWN_DELAY));
    expect(annonce()).toBe(zone);
    expect(zone?.textContent).toContain(PANNE);
    expect(document.body.textContent).toContain("Synchronisation de vos salons…");

    await act(async () => onSyncStatus(true));
    expect(document.body.textContent).not.toContain(PANNE);
  });
});
