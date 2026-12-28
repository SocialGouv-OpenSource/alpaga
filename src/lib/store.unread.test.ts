// « Marquer comme non lu » (#498) : un canal marqué non lu pendant qu'on y est ne redevient
// pas lu tout seul (message qui arrive, retour sur la fenêtre). En sortir puis y revenir le lit,
// en changeant de canal comme, au téléphone, en revenant à la liste (#1535).
// Ici, un faux moteur note les appels du store.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Backend, BackendEvents, Channel, Message } from "./types";

const ROOM = "!canal:exemple.org";
const OTHER = "!autre:exemple.org";
/** Le message au-dessus duquel on marque « non lu à partir d’ici » (#741). */
const message = { id: "m1", eventId: "$m1" } as Message;

let events: BackendEvents | null = null;
let channels: Channel[] = [];
/** Appels du store au moteur : « lu » ou « non lu », avec le salon. */
const calls: string[] = [];
/** Canal dont l'ouverture attend le serveur, jusqu'à sa réponse. */
let slow: string | null = null;
let answer = Promise.resolve();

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
        roomsSnapshot: async () => ({ teams: [], channels, sections: [], sectionOrder: [] }),
        threadsParticipated: async () => ({ items: [], loading: false }),
        savedMessages: async () => [],
        timelineOpen: (roomId: string) => (roomId === slow ? answer : Promise.resolve()),
        markRead: async (roomId: string, threadRoot?: string | null) => {
          if (!threadRoot) calls.push(`lu ${roomId}`);
        },
        setMarkedUnread: async (roomId: string, unread: boolean) => {
          calls.push(`${unread ? "non lu" : "lu"} ${roomId}`);
        },
      } as Record<string, unknown>,
      { get: (target, name: string) => (name in target ? target[name] : async () => undefined) },
    ) as unknown as Backend,
}));

const { closeChannel, enterDemo, getState, markCurrentRead, markUnreadFrom, openChannel, setChannelUnread } = await import("./store");

const channel = (id: string, over: Partial<Channel> = {}): Channel => ({
  id,
  teamIds: [],
  name: id,
  avatar: null,
  kind: "team",
  peer: null,
  external: null,
  encrypted: true,
  topic: "",
  memberCount: 2,
  unread: false,
  mentions: 0,
  unreadThreads: [],
  favourite: false,
  lowPriority: false,
  notify: null,
  invited: false,
  order: 0,
  section: null,
  aliases: [],
  ...over,
});

/** Le moteur renvoie la liste des salons, `ROOM` marqué non lu ou non. */
const rooms = (unread: boolean) =>
  events?.rooms({ teams: [], channels: [channel(ROOM, { unread }), channel(OTHER)], sections: [], sectionOrder: [] });

describe("marquer un canal comme non lu (#498)", () => {
  beforeEach(async () => {
    vi.useFakeTimers();
    vi.stubGlobal("window", globalThis);
    vi.stubGlobal("document", { hasFocus: () => true });
    channels = [channel(ROOM), channel(OTHER)];
    calls.length = 0;
    const started = enterDemo();
    await vi.advanceTimersByTimeAsync(2_000);
    await started;
    await openChannel(ROOM);
    calls.length = 0;
  });

  afterEach(() => {
    vi.clearAllTimers();
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  it("le canal ouvert, marqué non lu, le reste tant qu'on y est", async () => {
    await setChannelUnread(ROOM, true);
    expect(calls).toEqual([`non lu ${ROOM}`]);
    expect(getState().channels.find((c) => c.id === ROOM)?.unread).toBe(true);

    // Le moteur confirme ; un message arrive, la fenêtre reprend le focus : rien n'est lu.
    rooms(true);
    markCurrentRead();
    await vi.advanceTimersByTimeAsync(2_000);
    expect(calls).toEqual([`non lu ${ROOM}`]);
  });

  it("un accusé de lecture prévu juste avant la marque ne part plus", async () => {
    rooms(true);
    markCurrentRead();
    await vi.advanceTimersByTimeAsync(100);
    await setChannelUnread(ROOM, true);
    await vi.advanceTimersByTimeAsync(2_000);
    expect(calls).toEqual([`non lu ${ROOM}`]);
    expect(getState().channels.find((c) => c.id === ROOM)?.unread).toBe(true);
  });

  it("un accusé prévu avant la marque ne part pas non plus une fois le canal quitté (#827)", async () => {
    rooms(true);
    markCurrentRead();
    await vi.advanceTimersByTimeAsync(100);
    await setChannelUnread(ROOM, true);
    // Quitté avant l'heure de l'accusé : la garde du canal ouvert ne joue plus.
    await openChannel(OTHER);
    await vi.advanceTimersByTimeAsync(2_000);
    expect(calls).toEqual([`non lu ${ROOM}`]);
    expect(getState().channels.find((c) => c.id === ROOM)?.unread).toBe(true);
  });

  it("en sortir puis y revenir le lit", async () => {
    await setChannelUnread(ROOM, true);
    rooms(true);
    await openChannel(OTHER);
    await openChannel(ROOM);
    expect(calls).toEqual([`non lu ${ROOM}`, `lu ${ROOM}`]);
  });

  it("un autre canal, marqué non lu depuis la liste, est lu dès sa première ouverture (#621)", async () => {
    await setChannelUnread(OTHER, true);
    expect(calls).toEqual([`non lu ${OTHER}`]);
    events?.rooms({ teams: [], channels: [channel(ROOM), channel(OTHER, { unread: true })], sections: [], sectionOrder: [] });
    await openChannel(OTHER);
    expect(calls).toEqual([`non lu ${OTHER}`, `lu ${OTHER}`]);
  });

  it("un canal quitté avant de s'ouvrir n'est pas marqué lu (#1549)", async () => {
    let opened = () => {};
    answer = new Promise((resolve) => (opened = resolve));
    slow = OTHER;
    events?.rooms({ teams: [], channels: [channel(ROOM), channel(OTHER, { unread: true })], sections: [], sectionOrder: [] });
    const opening = openChannel(OTHER, true);
    await openChannel(ROOM, true);
    opened();
    await opening;
    expect(calls).toEqual([]);

    // Resté sur le canal, il est lu.
    await openChannel(OTHER, true);
    expect(calls).toEqual([`lu ${OTHER}`]);
    slow = null;
  });

  it("« Marquer comme lu » le lit tout de suite et lève la garde", async () => {
    await setChannelUnread(ROOM, true);
    rooms(true);
    await setChannelUnread(ROOM, false);
    expect(calls).toEqual([`non lu ${ROOM}`, `lu ${ROOM}`]);
    expect(getState().channels.find((c) => c.id === ROOM)?.unread).toBe(false);
  });

  it("le canal ouvert et celui marqué depuis la liste gardent leur place jusqu'au prochain canal ouvert (#857)", async () => {
    // Ouvert lu : il reste dans sa section même si un message le rend non lu.
    expect(getState().unreadHeld).toEqual({ [ROOM]: false });
    await setChannelUnread(OTHER, true);
    expect(getState().unreadHeld).toEqual({ [ROOM]: false, [OTHER]: false });
    // Rouvrir le canal ouvert libère les autres ; le sien garde sa place.
    await openChannel(ROOM);
    expect(getState().unreadHeld).toEqual({ [ROOM]: false });
  });

  it("au téléphone, revenir à la liste laisse le canal non lu, et y retourner le lit (#1535)", async () => {
    await setChannelUnread(ROOM, true);
    rooms(true);
    closeChannel();
    // De retour dans la liste, rien n'est lu : le canal y reste non lu.
    await vi.advanceTimersByTimeAsync(2_000);
    expect(calls).toEqual([`non lu ${ROOM}`]);
    expect(getState().channels.find((c) => c.id === ROOM)?.unread).toBe(true);
    await openChannel(ROOM);
    expect(calls).toEqual([`non lu ${ROOM}`, `lu ${ROOM}`]);
  });

  it("la marque « non lu à partir d’ici » survit à la première sortie, puis tombe à la seconde (#1535)", async () => {
    await markUnreadFrom(ROOM, message);
    rooms(true);
    // Première sortie : la marque reste, pour la visite qui la montre une dernière fois.
    closeChannel();
    expect(getState().unreadFrom[ROOM]).toBe(message.id);
    await openChannel(ROOM);
    expect(calls).toEqual([`non lu ${ROOM}`, `lu ${ROOM}`]);
    // Cette visite l'a relue : la sortie suivante l'oublie, comme un changement de canal.
    closeChannel();
    expect(getState().unreadFrom[ROOM]).toBeUndefined();
  });
});
