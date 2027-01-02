// Au téléphone, « Messages enregistrés », « Rappels » et « Épinglés » sont des couches par-dessus
// le canal. Aller à un message depuis l'une d'elles la referme : sans cela, le canal s'ouvre
// dessous et le toucher semble sans effet (#1538). Vers un fil, il prend la place de la couche.
// Au bureau, le panneau reste ouvert (`store.timelines.test.ts`). Ici, l'interface d'un
// téléphone, et un faux moteur. Les épinglés n'ont pas d'entrée au téléphone : seul cet essai
// les couvre.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Backend, BackendEvents, Channel, Message } from "./types";

vi.mock("../mobile/platform", () => ({ IS_MOBILE: true, IS_ANDROID: true, SYSTEM_COPY_FEEDBACK: false }));

const ROOM = "!canal:exemple.org";
const ROOT = "$racine";
const ITEM = "$canal/2";

let events: BackendEvents | null = null;
/** Timelines que le store a fermées chez le moteur, fils compris. */
const closed: string[] = [];

const message = (i: number): Message => ({
  id: `${ROOM}/${i}`,
  eventId: `$${ROOM}/${i}`,
  sender: "@alice:exemple.org",
  senderName: "Alice",
  senderAvatar: null,
  ts: 1_000 + i,
  body: `message ${i}`,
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
        roomsSnapshot: async () => ({ teams: [], channels: [channel()], sections: [], sectionOrder: [] }),
        threadsParticipated: async () => ({ items: [], loading: false }),
        savedMessages: async () => [],
        remindersList: async () => [],
        timelineOpen: async (roomId: string, threadRoot: string | null) => {
          const items = [message(1), message(2)];
          setTimeout(() => events?.timeline({ roomId, threadRoot, items, atStart: true }), 10);
        },
        timelineClose: async (roomId: string, threadRoot?: string | null) => {
          closed.push(threadRoot ? `${roomId}|${threadRoot}` : roomId);
        },
      } as Record<string, unknown>,
      { get: (target, name: string) => (name in target ? target[name] : async () => undefined) },
    ) as unknown as Backend,
}));

const { enterDemo, getState, goToMessage, openChannel, openPanel, openPins, openReminder, openThread } = await import(
  "./store"
);

function channel(): Channel {
  return {
    id: ROOM,
    teamIds: [],
    name: "canal",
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
  };
}

describe("les couches du téléphone se referment sur le message qu'elles montrent (#1538)", () => {
  beforeEach(async () => {
    vi.useFakeTimers();
    vi.stubGlobal("window", globalThis);
    vi.stubGlobal("document", { hasFocus: () => true, querySelector: () => null });
    vi.stubGlobal("CSS", { escape: (text: string) => text });
    closed.length = 0;
    const started = enterDemo();
    await vi.advanceTimersByTimeAsync(2_000);
    await started;
    await openChannel(ROOM);
    await vi.advanceTimersByTimeAsync(100);
  });

  afterEach(() => {
    vi.clearAllTimers();
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  /** Ce qui reste affiché une fois le message ouvert. */
  const shown = () => ({ rhs: getState().rhs, view: getState().view, channel: getState().channelId });

  it("depuis « Messages enregistrés », le canal du message apparaît, la vue s'efface", async () => {
    openPanel("saved");
    expect(getState().rhs?.kind).toBe("saved");
    await goToMessage(ROOM, ITEM);
    expect(shown()).toEqual({ rhs: null, view: "channel", channel: ROOM });
  });

  it("depuis « Rappels », le rappel ouvert efface la vue", async () => {
    openPanel("reminders");
    await openReminder({
      key: ITEM,
      roomId: ROOM,
      roomName: "canal",
      threadRoot: null,
      sender: "@alice:exemple.org",
      senderName: "Alice",
      body: "message 2",
      ts: 1_002,
      at: Date.now(),
    });
    expect(shown()).toEqual({ rhs: null, view: "channel", channel: ROOM });
  });

  it("depuis « Messages épinglés » du canal, l'épinglé ouvert efface la vue", async () => {
    openPins(ROOM);
    expect(getState().rhs?.kind).toBe("pins");
    await goToMessage(ROOM, ITEM);
    expect(shown()).toEqual({ rhs: null, view: "channel", channel: ROOM });
  });

  it("d'un fil ouvert, un message du canal referme le fil, chez le moteur aussi", async () => {
    await openThread(ROOM, ROOT);
    await vi.advanceTimersByTimeAsync(100);
    expect(getState().rhs).toEqual({ kind: "thread", roomId: ROOM, rootId: ROOT });
    closed.length = 0;
    await goToMessage(ROOM, ITEM);
    expect(shown()).toEqual({ rhs: null, view: "channel", channel: ROOM });
    expect(closed).toEqual([`${ROOM}|${ROOT}`]);
  });

  it("vers un fil, le fil prend la place de la vue", async () => {
    openPanel("saved");
    await goToMessage(ROOM, ITEM, ROOT);
    expect(getState().rhs).toEqual({ kind: "thread", roomId: ROOM, rootId: ROOT });
  });
});
