// Droits du canal ouvert (#1681) : un rôle donné ou retiré par un administrateur, pendant la
// visite, se lit sans rouvrir le canal. Le moteur prévient ; « Supprimer » suit, et le panneau
// « Membres » comme la liste des mentions se relisent avec `membersVersion`. Un autre salon ne
// réveille rien.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Backend, BackendEvents, Channel, Message, RoomRights } from "./types";

const ROOM = "!canal:exemple.org";
const OTHER = "!autre:exemple.org";
const TEAM = "!equipe:exemple.org";
/** Une équipe sans canal : la choisir cache le canal ouvert, que le moteur garde. */
const EMPTY = "!equipe-vide:exemple.org";

const channel = (id: string) =>
  ({ id, teamIds: [TEAM], name: "canal", kind: "team", mentions: 0, unreadThreads: [], aliases: [] }) as unknown as Channel;
const teams = [TEAM, EMPTY].map((id, order) => ({ id, name: id, avatar: null, order }));

/** Les prochaines ouvertures que le moteur refuse. */
let refusals = 0;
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
        roomsSnapshot: async () => ({ teams, channels: [channel(ROOM), channel(OTHER)], sections: [], sectionOrder: [] }),
        threadsParticipated: async () => ({ items: [], loading: false }),
        savedMessages: async () => [],
        timelineOpen: async () => {
          if (refusals-- > 0) throw "ouverture refusée";
        },
        roomRights: async (): Promise<RoomRights> => {
          reads++;
          return rights;
        },
      } as Record<string, unknown>,
      { get: (target, name: string) => (name in target ? target[name] : async () => undefined) },
    ) as unknown as Backend,
}));

const { canDelete, enterDemo, getState, openChannel, selectTeam } = await import("./store");

describe("droits du canal ouvert : un rôle changé ailleurs se lit sans rouvrir (#1681)", () => {
  beforeEach(async () => {
    vi.useFakeTimers();
    vi.stubGlobal("window", globalThis);
    vi.stubGlobal("document", { hasFocus: () => false });
    rights = { canRedactOwn: true, canRedactOthers: false };
    const started = enterDemo();
    await vi.advanceTimersByTimeAsync(2_000);
    await started;
    await openChannel(OTHER);
    reads = 0;
    // L’ouverture lit les droits du canal.
    await openChannel(ROOM);
    await vi.advanceTimersByTimeAsync(0);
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

  it("`membersVersion` avance : « Membres » et les mentions sont à relire", () => {
    const before = getState().membersVersion;
    events?.rightsChanged(ROOM);
    expect(getState().membersVersion).toBe(before + 1);
  });

  it("vaut pour le canal qu’une équipe sans canal cache : le moteur le garde ouvert", async () => {
    selectTeam(EMPTY);
    expect(getState().channelId).toBeNull();
    const before = getState().membersVersion;
    events?.rightsChanged(ROOM);
    expect(getState().membersVersion).toBe(before + 1);
  });

  it("vaut pour le canal affiché dont une première ouverture a été refusée", async () => {
    await openChannel(OTHER);
    refusals = 1;
    await Promise.all([openChannel(ROOM), openChannel(ROOM)]);
    const before = getState().membersVersion;
    events?.rightsChanged(ROOM);
    expect(getState().membersVersion).toBe(before + 1);
  });

  it("ne fait rien pour un canal quitté", async () => {
    const before = getState().membersVersion;
    events?.rightsChanged(OTHER);
    await vi.advanceTimersByTimeAsync(0);
    expect(reads).toBe(1);
    expect(getState().membersVersion).toBe(before);
  });
});
