// Les gestes qui ne se disaient pas (#1960) : enregistrés, rappel, réaction, invitation refusée.
// Une phrase quand le moteur a répondu, l’erreur seule s’il échoue ; et rien de plus au bureau quand
// le bouton qui garde le focus dit déjà son nouvel état. Le moteur répond après le serveur, sauf pour
// un rappel, gardé sur l’appareil, et pour une réaction ajoutée : dès sa mise en file, quand sa
// pastille s’affiche. Un refus du serveur après coup n’est donc pas joué ici. Un faux moteur.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Backend, Message, SavedMessage } from "./types";

const screen = vi.hoisted(() => ({ mobile: false }));
const engine = vi.hoisted(() => ({ refuse: false }));
const answer = (value?: unknown) => async () => {
  if (engine.refuse) throw new Error("Refus de Tchap");
  return value;
};

vi.mock("../mobile/platform", async (original) =>
  Object.defineProperty({ ...(await original<object>()) }, "IS_MOBILE", { get: () => screen.mobile, enumerable: true }),
);
vi.mock("./demo", () => ({
  createDemoBackend: (): Backend =>
    new Proxy(
      {
        mode: "demo",
        on: async () => () => {},
        sessionState: async () => ({ kind: "ready", userId: "@moi:exemple.org", displayName: "Moi", avatar: null, verified: true }),
        roomsSnapshot: async () => ({ teams: [], channels: [], sections: [], sectionOrder: [] }),
        threadsParticipated: async () => ({ items: [], loading: false }),
        savedList: async () => [],
        savedImport: async () => [],
        savedAdd: answer([]),
        savedRemove: answer([]),
        remindersList: async () => [],
        reminderRemove: answer([]),
        toggleReaction: answer(),
        leave: answer(),
      } as Record<string, unknown>,
      { get: (target, name: string) => (name in target ? target[name] : async () => undefined) },
    ) as unknown as Backend,
}));

const { declineInvite, enterDemo, getState, removeReminder, removeSaved, setState, toggleSaved } = await import("./store");
const { addReaction, toggleReaction } = await import("./reactions");

const SALON = "!salon:exemple.org";
const message = (mine?: string) =>
  ({
    id: "m1",
    eventId: "$m1",
    sender: "@alice:exemple.org",
    senderName: "Alice",
    senderAvatar: null,
    body: "Bonjour",
    ts: 1,
    reactions: mine ? [{ key: mine, count: 1, mine: true, senders: [] }] : [],
  }) as unknown as Message;
const enregistre = { key: "$m1", roomId: SALON, body: "Bonjour", ts: 1 } as unknown as SavedMessage;

/** Ce qui se dit dans les trois secondes après `geste`. */
async function heard(geste: () => unknown): Promise<string[]> {
  setState({ spoken: null });
  void geste();
  const said: string[] = [];
  let last: string | null = null;
  for (let at = 0; at < 3_000; at += 50) {
    const { spoken } = getState();
    if (spoken && spoken !== last) said.push(spoken);
    last = spoken;
    await vi.advanceTimersByTimeAsync(50);
  }
  return said;
}

beforeEach(async () => {
  vi.useFakeTimers();
  vi.stubGlobal("window", globalThis);
  vi.stubGlobal("document", { hasFocus: () => true });
  screen.mobile = false;
  engine.refuse = false;
  const started = enterDemo();
  await vi.advanceTimersByTimeAsync(2_000);
  await started;
  setState({ saved: [], spoken: null, toast: null });
});

afterEach(async () => {
  await vi.advanceTimersByTimeAsync(10_000);
  vi.clearAllTimers();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

const retirer = () => (setState({ saved: [enregistre] }), removeSaved("$m1"));
const basculer = () => (setState({ saved: [enregistre] }), toggleSaved(SALON, null, message()));

describe("au bureau comme au téléphone", () => {
  const gestes: [string, () => unknown, string][] = [
    ["retirer un message du volet « Enregistrés »", retirer, "Message retiré des enregistrés."],
    ["annuler un rappel", () => removeReminder("$m1"), "Rappel annulé."],
    ["refuser une invitation", () => declineInvite(SALON), "Invitation refusée."],
    ["choisir un emoji dans le sélecteur", () => addReaction(SALON, null, message(), "🎉"), "Réaction 🎉 ajoutée."],
  ];
  for (const [nom, geste, phrase] of gestes) {
    it(`${nom} : une phrase`, async () => {
      expect(await heard(geste)).toEqual([phrase]);
    });
    it(`${nom}, en échec dans le moteur : l’erreur seule`, async () => {
      engine.refuse = true;
      expect(await heard(geste)).toEqual([]);
      expect(getState().toast).toContain("Refus de Tchap");
    });
  }
});

describe("le bouton du message", () => {
  it("au bureau, son nouvel état suffit : rien de plus", async () => {
    expect(await heard(() => toggleSaved(SALON, null, message()))).toEqual([]);
    expect(await heard(basculer)).toEqual([]);
    expect(await heard(() => toggleReaction(SALON, null, message(), "👍"))).toEqual([]);
  });

  it("au téléphone, la feuille se ferme : une phrase", async () => {
    screen.mobile = true;
    expect(await heard(() => toggleSaved(SALON, null, message()))).toEqual(["Message enregistré."]);
    expect(await heard(basculer)).toEqual(["Message retiré des enregistrés."]);
    expect(await heard(() => toggleReaction(SALON, null, message(), "👍", true))).toEqual(["Réaction 👍 ajoutée."]);
    expect(await heard(() => toggleReaction(SALON, null, message("👍"), "👍", true))).toEqual(["Réaction 👍 retirée."]);
  });
});
