// Signaler un message (#784, #825), côté page : ce qui se signale, et la fenêtre qui ne se
// ferme pas à la place d'une autre quand la réponse du serveur tarde.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Backend, BackendEvents, Channel, Message } from "./types";

const ROOM = "!canal:exemple.org";

/** Les signalements en attente de réponse : `release` les fait aboutir. */
const pending: Array<() => void> = [];
const sent: string[][] = [];

vi.mock("./demo", () => ({
  createDemoBackend: (): Backend =>
    new Proxy(
      {
        mode: "demo",
        on: async (_: BackendEvents) => () => {},
        sessionState: async () => ({ kind: "ready", userId: "@moi:exemple.org", displayName: "Moi", avatar: null, verified: true }),
        roomsSnapshot: async () => ({ teams: [], channels: [{ id: ROOM, encrypted: true } as Channel], sections: [], sectionOrder: [] }),
        threadsParticipated: async () => ({ items: [], loading: false }),
        savedMessages: async () => [],
        reportMessage: (roomId: string, eventId: string, reason: string) =>
          new Promise<void>((resolve) => {
            sent.push([roomId, eventId, reason]);
            pending.push(resolve);
          }),
      } as Record<string, unknown>,
      { get: (target, name: string) => (name in target ? target[name] : async () => undefined) },
    ) as unknown as Backend,
}));

const { askReport, canReport, confirmReport, enterDemo, getState, openModal } = await import("./store");

const message = (over: Partial<Message>): Message =>
  ({ id: "m1", eventId: "$message", kind: "text", own: false, sendState: null, sender: "@autre:exemple.org", senderName: "Autre", senderAvatar: null, ts: 1, body: "Bonjour", ...over }) as Message;

describe("signaler un message (#784)", () => {
  beforeEach(async () => {
    vi.useFakeTimers();
    vi.stubGlobal("window", globalThis);
    vi.stubGlobal("document", { hasFocus: () => true });
    pending.length = 0;
    sent.length = 0;
    const started = enterDemo();
    await vi.advanceTimersByTimeAsync(2_000);
    await started;
  });

  afterEach(() => {
    vi.clearAllTimers();
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  it("ce qui se signale : le message d'un autre, même illisible, ou un sondage", () => {
    expect(canReport(message({}))).toBe(true);
    expect(canReport(message({ kind: "utd" }))).toBe(true);
    expect(canReport(message({ kind: "poll" }))).toBe(true);
    expect(canReport(message({ own: true }))).toBe(false);
    expect(canReport(message({ eventId: null }))).toBe(false);
    expect(canReport(message({ sendState: "sending" }))).toBe(false);
    expect(canReport(message({ kind: "membership" }))).toBe(false);
    expect(canReport(message({ kind: "redacted" }))).toBe(false);
  });

  it("le signalement part avec son motif, et la fenêtre se ferme", async () => {
    askReport(ROOM, message({}));
    expect(getState().modal).toBe("report-message");
    const done = confirmReport("Hameçonnage");
    expect(sent).toEqual([[ROOM, "$message", "Hameçonnage"]]);
    pending[0]();
    expect(await done).toBeNull();
    expect(getState().modal).toBeNull();
    expect(getState().reporting).toBeNull();
    expect(getState().toast).toBe("Message signalé à la modération de Tchap.");
  });

  it("une autre fenêtre, ouverte pendant l'envoi, ne se ferme pas à sa place", async () => {
    askReport(ROOM, message({}));
    const done = confirmReport("");
    openModal("account");
    pending[0]();
    expect(await done).toBeNull();
    expect(getState().modal).toBe("account");
    expect(getState().reporting).toBeNull();
  });
});
