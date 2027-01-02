// @vitest-environment jsdom
// « Tous » au passage (#1023, #1033) : le moteur range les canaux que l'étape « Les canaux » a
// montrés, pas ceux qu'il admet au clic sur « Activer », trois étapes plus loin. Essayé sur la
// vraie démo (`?synthese-assistant`), qui suit `all_scope` du moteur, la fenêtre dessinée.

import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Backend } from "../lib/types";

const captured = vi.hoisted(() => {
  window.history.replaceState(null, "", "/?synthese-assistant");
  const g = globalThis as unknown as { matchMedia?: unknown };
  g.matchMedia ??= (media: string) => ({
    matches: false,
    media,
    onchange: null,
    addEventListener: () => {},
    removeEventListener: () => {},
    addListener: () => {},
    removeListener: () => {},
    dispatchEvent: () => false,
  });
  return { backend: null as Backend | null };
});

vi.mock("../lib/demo", async (importOriginal) => {
  const real = await importOriginal<typeof import("../lib/demo")>();
  return { ...real, createDemoBackend: () => (captured.backend = real.createDemoBackend()) };
});

const store = await import("../lib/store");
const { Modals } = await import("./Dialogs");

function DigestWindowOnly() {
  const modal = store.useStore((s) => s.modal);
  return modal === "digest" ? <Modals /> : null;
}

let host: HTMLDivElement;
let root: Root;
const label = (start: string) => [...document.querySelectorAll("label")].find((l) => l.textContent?.startsWith(start)) ?? null;
const button = (name: string) => [...document.querySelectorAll("button")].find((b) => b.textContent?.trim() === name) ?? null;
/** Le nombre que l'étape « Les canaux » dit sous « Tous ». */
const counted = () => Number(/(\d+) canaux aujourd’hui/.exec(label("Tous les canaux que la synthèse peut lire")?.textContent ?? "")?.[1]);
/** Les canaux que la démo dit lisibles, triés comme elle range « Tous ». */
const admitted = () =>
  store
    .getState()
    .digest.joinedRooms.filter((r) => r.exclusion === null)
    .map((r) => r.roomId)
    .sort();

/** L'assistant ouvert sur « Les canaux », « Tous » choisi. */
async function allChosen() {
  (globalThis as unknown as { IS_REACT_ACT_ENVIRONMENT: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
  await act(async () => store.enterDemo());
  await vi.waitFor(() => expect(store.getState().digest.available && store.getState().channels.length > 0).toBe(true), {
    timeout: 5000,
  });
  host = document.createElement("div");
  document.body.append(host);
  root = createRoot(host);
  await act(async () => root.render(<DigestWindowOnly />));
  await act(async () => store.openDigestSetup());
  await act(async () => store.editDigestDraft({ consent: true, baseUrl: "https://modeles.exemple.fr", model: "modele-rapide", step: 2 }));
  const all = label("Tous les canaux que la synthèse peut lire")?.querySelector("input");
  if (!all) throw new Error("pas de choix « Tous »");
  await act(async () => all.click());
  expect(admitted()).not.toContain("secu");
  expect(counted()).toBe(admitted().length);
}

/** « veille-sécurité » rejoint depuis un autre appareil. */
async function joinedElsewhere() {
  await act(async () => captured.backend?.join("secu", []));
  await vi.waitFor(() => expect(store.getState().channels.some((c) => c.id === "secu")).toBe(true), { timeout: 5000 });
}

/** La suite de l'assistant, jusqu'à « Activer » et la Synthèse rangée. */
async function activate() {
  await act(async () => store.installEngine());
  await vi.waitFor(() => expect(store.getState().digestEngine.state?.installed).toBe(true), { timeout: 5000 });
  await act(async () => store.editDigestDraft({ step: 5 }));
  const activer = button("Activer");
  if (!activer) throw new Error("pas de bouton « Activer »");
  expect(activer.disabled).toBe(false);
  await act(async () => activer.click());
  await vi.waitFor(() => expect(store.getState().digest.enabled).toBe(true), { timeout: 5000 });
}

describe("« Tous » au passage, sur la démo (#1023)", () => {
  beforeEach(() => {
    // Le temps passe comme d'habitude, pour les attentes de la démo ; ses minuteries s'arrêtent avec l'essai.
    vi.useFakeTimers({ shouldAdvanceTime: true });
    captured.backend = null;
  });

  afterEach(async () => {
    await act(async () => root?.unmount());
    host?.remove();
    await act(async () => store.logout());
    // La confirmation simulée de la clé et l'effacement d'une annonce attendent encore (#1787).
    vi.clearAllTimers();
    vi.useRealTimers();
  });

  it("un canal rejoint après l'étape « Les canaux » n'est pas lu d'office : il attend d'être ajouté", async () => {
    await allChosen();
    const shown = admitted();
    await act(async () => store.editDigestDraft({ step: 3 }));
    await joinedElsewhere();
    await activate();
    expect(store.getState().digest.config?.scope.rooms).toEqual(shown);
    expect(store.getState().digest.pendingRooms).toContain("secu");
  });

  it("un canal rejoint pendant que l'étape « Les canaux » est à l'écran est compté, et lu", async () => {
    await allChosen();
    await joinedElsewhere();
    await vi.waitFor(() => expect(admitted()).toContain("secu"), { timeout: 5000 });
    expect(counted()).toBe(admitted().length);
    const shown = admitted();
    await activate();
    expect(store.getState().digest.config?.scope.rooms).toEqual(shown);
    expect(store.getState().digest.pendingRooms).not.toContain("secu");
  });
});
