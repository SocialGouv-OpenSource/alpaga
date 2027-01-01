// @vitest-environment jsdom
// Demande de vérification partie d’un autre appareil du compte (#1725) : elle s’ouvre dans l’app,
// déjà vérifiée ou non, et se ferme d’elle-même quand elle n’a plus d’objet. Ici, un faux moteur.

import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { Backend, SessionState } from "../lib/types";

const sent = vi.hoisted(() => [] as string[]);

vi.mock("../lib/links", async (original) => ({
  ...(await original<typeof import("../lib/links")>()),
  isTauri: () => true,
}));
vi.mock("../lib/tauri", () => ({
  createTauriBackend: (): Backend =>
    new Proxy({ mode: "tauri" } as Record<string, unknown>, {
      get: (target, name: string) =>
        name in target
          ? target[name]
          : async () => {
              if (name.startsWith("verification")) sent.push(name);
            },
    }) as unknown as Backend,
}));

const { RecoveryDialog } = await import("./Welcome");
const { getState, onSession, onVerification, setState } = await import("../lib/store");

const ready = (verified: boolean): SessionState => ({
  kind: "ready",
  userId: "@moi:exemple.org",
  displayName: "Moi",
  avatar: null,
  verified,
});
const EMOJIS = [{ index: 0, symbol: "🐶", description: "Dog" }];
let root: Root;
const dialog = () => document.querySelector('[role="dialog"]');
const text = () => (dialog()?.textContent ?? "").replace(/\u00a0/g, " ");
const button = (name: string) => [...document.querySelectorAll("button")].find((b) => b.textContent === name)!;
const click = (name: string) => act(async () => button(name).click());
const step = (update: Parameters<typeof onVerification>[0]) => act(async () => onVerification(update));
const ask = () => step({ stage: "received", device: "Element sur Mac" });

beforeEach(async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  sent.length = 0;
  setState({ session: ready(true), verification: null, verificationReceived: false, showRecovery: false });
  document.body.innerHTML = "<div></div>";
  root = createRoot(document.body.firstElementChild!);
  await act(async () => root.render(<RecoveryDialog />));
});

afterEach(async () => {
  await act(async () => root.unmount());
  vi.unstubAllGlobals();
});

it("s’ouvre dans une session déjà vérifiée, et va jusqu’à la fin", async () => {
  expect(dialog()).toBeNull();
  await ask();
  expect(text()).toContain("L’appareil « Element sur Mac », connecté à votre compte, demande une vérification.");
  // Une touche Entrée déjà partie n’accepte rien.
  expect(document.activeElement).toBe(dialog());

  await click("Accepter");
  expect(sent).toEqual(["verificationAccept"]);
  expect(text()).not.toContain("Ouvrez Tchap");
  await step({ stage: "emojis", emojis: EMOJIS });
  expect(text()).toContain("🐶");
  await click("Ils correspondent");
  await step({ stage: "done" });
  // Le moteur redit que la session est ouverte : la fin reste à lire.
  await act(async () => onSession(ready(true)));
  expect(text()).toContain("Vérification réussie.");

  await click("Fermer");
  expect(dialog()).toBeNull();
  expect(sent, "une vérification finie ne s’annule pas").toEqual(["verificationAccept", "verificationConfirm"]);
});

it("se refuse par le bouton ou par Échap", async () => {
  await ask();
  await click("Refuser");
  expect(dialog()).toBeNull();

  await ask();
  await act(async () => {
    dialog()!.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
  });
  expect(dialog()).toBeNull();
  expect(sent).toEqual(["verificationCancel", "verificationCancel"]);
});

it("se ferme sans rien dire quand la demande est annulée, expirée ou acceptée ailleurs", async () => {
  await ask();
  await step({ stage: "cancelled", reason: "La demande a été prise en charge par un autre de vos appareils." });
  expect(dialog()).toBeNull();
  expect(getState().verificationReceived).toBe(false);
});

it("dit pourquoi elle s’arrête une fois acceptée", async () => {
  await ask();
  await click("Accepter");
  await step({ stage: "cancelled", reason: "Vérification refusée sur l’autre appareil." });
  expect(text()).toContain("Vérification refusée sur l’autre appareil.");
  expect(button("Réessayer")).toBeUndefined();
  await click("Fermer");
  expect(dialog()).toBeNull();
});

it("reste affichée si elle arrive avant l’ouverture de la session, et part avec elle", async () => {
  setState({ session: { kind: "syncing", userId: "@moi:exemple.org" } as SessionState });
  await ask();
  await act(async () => onSession(ready(false)));
  expect(text()).toContain("Demande de vérification");
  await act(async () => onSession({ kind: "loggedOut", error: null } as SessionState));
  expect(getState().verification).toBeNull();
});
