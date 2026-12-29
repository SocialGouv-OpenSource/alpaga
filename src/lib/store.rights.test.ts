// Droits du canal ouvert (#1681) : un rôle donné ou retiré par un administrateur, pendant la
// visite, se lit sans rouvrir le canal. Le moteur prévient ; « Supprimer » suit, et le panneau
// « Membres » comme la liste des mentions se relisent avec `membersVersion`. Un autre salon ne
// réveille rien.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Backend, BackendEvents, Message, RoomRights } from "./types";

const ROOM = "!canal:exemple.org";
const OTHER = "!autre:exemple.org";

/** Ce que le store a branché sur le faux moteur. */
let events: BackendEvents | null = null;
/** Droits que le faux moteur rend, et le nombre de lectures. */
let rights: RoomRights = { canRedactOwn: true, canRedactOthers: false };
let reads = 0;

/** Un message d’un autre, que « Supprimer » ne propose qu’aux modérateurs. */
const theirs = (id: string): Message => ({
  id,
  eventId: `$${id}`,
  sender: "@alice:exemple.org",
  senderName: "Alice",
  senderAvatar: null,
  ts: 1_000,
  body: "bonjour",
  html: null,
  kind: "text",
  attachment: null,
  own: false,
  highlighted: false,
  edited: false,
  reactions: [],
  thread: null,
  sendState: null,
  readers: [],
  readersCount: 0,
});

vi.mock("./demo", () => ({
  createDemoBackend: (): Backend =>
    new Proxy(
      {
        mode: "demo",
        on: async (next: BackendEvents) => {
          events = next;
          return () => {};
        },
        sessionState: async () => ({ kind: "ready", userId: "@moi:exemple.org", displayName: "Moi", avatar: null, verified: true }),
        roomsSnapshot: async () => ({ teams: [], channels: [], sections: [], sectionOrder: [] }),
        threadsParticipated: async () => ({ items: [], loading: false }),
        savedMessages: async () => [],
        roomRights: async (): Promise<RoomRights> => {
          reads++;
          return rights;
        },
      } as Record<string, unknown>,
      { get: (target, name: string) => (name in target ? target[name] : async () => undefined) },
    ) as unknown as Backend,
}));

const { canDelete, enterDemo, getState, loadRights, setState } = await import("./store");

describe("droits du canal ouvert : un rôle changé ailleurs se lit sans rouvrir (#1681)", () => {
  beforeEach(async () => {
    vi.useFakeTimers();
    vi.stubGlobal("window", globalThis);
    vi.stubGlobal("document", { hasFocus: () => false });
    rights = { canRedactOwn: true, canRedactOthers: false };
    reads = 0;
    const started = enterDemo();
    await vi.advanceTimersByTimeAsync(2_000);
    await started;
    // Le canal est ouvert, et ses droits lus à son ouverture, comme fait `openChannel`.
    setState({ view: "channel", channelId: ROOM });
    await loadRights(ROOM);
  });

  afterEach(() => {
    vi.clearAllTimers();
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  it("relit les droits quand le moteur dit qu’ils ont changé, et « Supprimer » suit", async () => {
    expect(reads).toBe(1);
    expect(canDelete(getState(), ROOM, theirs("a"))).toBe(false);

    // Un administrateur nomme la personne modératrice, d’un autre appareil.
    rights = { canRedactOwn: true, canRedactOthers: true };
    events?.rightsChanged(ROOM);
    await vi.advanceTimersByTimeAsync(0);
    expect(reads).toBe(2);
    expect(canDelete(getState(), ROOM, theirs("a"))).toBe(true);

    // Le droit se retire : le bouton s’en va.
    rights = { canRedactOwn: true, canRedactOthers: false };
    events?.rightsChanged(ROOM);
    await vi.advanceTimersByTimeAsync(0);
    expect(reads).toBe(3);
    expect(canDelete(getState(), ROOM, theirs("a"))).toBe(false);
  });

  it("fait relire « Membres » et les mentions : `membersVersion` avance", () => {
    const before = getState().membersVersion;
    events?.rightsChanged(ROOM);
    expect(getState().membersVersion).toBe(before + 1);
  });

  it("ne fait rien pour un salon qui n’est pas le canal ouvert", async () => {
    const before = getState().membersVersion;
    events?.rightsChanged(OTHER);
    await vi.advanceTimersByTimeAsync(0);
    expect(reads).toBe(1);
    expect(getState().membersVersion).toBe(before);
  });
});
