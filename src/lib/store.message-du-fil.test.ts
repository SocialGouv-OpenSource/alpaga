// @vitest-environment jsdom
//
// « Voir dans le canal » (#1673) : le message qui a lancé un fil est aussi en tête du panneau.
// Quand le canal ne l’a pas encore, parce qu’il est ancien, on attend qu’il y arrive : le message
// du panneau n’est pas pris pour lui. Ici, un faux moteur et deux messages posés dans la page.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Backend, BackendEvents, Channel, Message } from "./types";

vi.hoisted(() => {
  window.matchMedia = (query: string) =>
    ({ matches: false, media: query, addEventListener() {}, removeEventListener() {} }) as unknown as MediaQueryList;
  Element.prototype.scrollIntoView = () => {};
});

const ROOM = "!canal:exemple.org";
const ROOT = "$racine";
const OTHER = "!autre:exemple.org";

let events: BackendEvents | null = null;
const focused: string[] = [];
/** Le serveur ne rend pas le message, après le même délai. */
let refused = false;

const message = (eventId: string): Message => ({
  id: eventId,
  eventId,
  sender: "@alice:exemple.org",
  senderName: "Alice",
  senderAvatar: null,
  ts: 1_000,
  body: "message",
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

const channel: Channel = {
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

/** Pose dans la page le message qui a lancé le fil, comme le feraient le canal et le panneau. */
function show(zone: "main" | "rhs") {
  const el = document.createElement("div");
  el.className = "msg";
  el.tabIndex = -1;
  el.dataset.eventId = ROOT;
  document.querySelector(`.${zone}`)?.append(el);
  return el;
}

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
        roomsSnapshot: async () => ({ teams: [], channels: [channel, { ...channel, id: OTHER, name: "autre", order: 1 }], sections: [], sectionOrder: [] }),
        threadsParticipated: async () => ({ items: [], loading: false }),
        savedMessages: async () => [],
        timelineOpen: async (roomId: string, threadRoot: string | null) => {
          const items = [message(threadRoot ?? "$recent")];
          setTimeout(() => events?.timeline({ roomId, threadRoot, items, atStart: !!threadRoot }), 10);
        },
        // Le canal s’ouvre autour du message, qui met un moment à venir.
        timelineFocus: async (roomId: string, eventId: string) => {
          focused.push(eventId);
          if (refused) {
            await new Promise((resolve) => setTimeout(resolve, 400));
            throw new Error("message introuvable");
          }
          setTimeout(() => {
            events?.timeline({ roomId, threadRoot: null, items: [message(eventId)], atStart: false, focus: { eventId, atEnd: false } });
            show("main");
          }, 400);
        },
      } as Record<string, unknown>,
      { get: (target, name: string) => (name in target ? target[name] : async () => undefined) },
    ) as unknown as Backend,
}));

const { enterDemo, getState, goToMessage, openChannel, openThread, setState } = await import("./store");

async function settle<T>(running: Promise<T>, ms = 200) {
  await vi.advanceTimersByTimeAsync(ms);
  return running;
}

describe("aller au message qui a lancé le fil ouvert (#1673)", () => {
  beforeEach(async () => {
    vi.useFakeTimers();
    vi.stubGlobal("CSS", { escape: (text: string) => text.replace(/[^\w-]/g, "\\$&") });
    document.body.innerHTML = '<main class="main"></main><aside class="rhs"></aside>';
    focused.length = 0;
    refused = false;
    setState({ toast: null });
    await settle(enterDemo(), 2_000);
    await settle(openThread(ROOM, ROOT));
  });

  afterEach(() => {
    vi.clearAllTimers();
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  it("message ancien : on attend celui du canal, et le fil reste ouvert", async () => {
    const inPanel = show("rhs");
    await settle(goToMessage(ROOM, ROOT));
    expect(focused).toEqual([ROOT]);
    // Le canal se charge encore : le message du panneau n’est ni signalé ni mis au focus.
    expect(inPanel.classList.contains("found")).toBe(false);
    await vi.advanceTimersByTimeAsync(400);
    const inChannel = document.querySelector<HTMLElement>(".main .msg");
    expect(inChannel?.classList.contains("found")).toBe(true);
    expect(document.activeElement).toBe(inChannel);
    expect(inPanel.classList.contains("found")).toBe(false);
    expect(getState().rhs).toEqual({ kind: "thread", roomId: ROOM, rootId: ROOT });
  });

  it("vers un message du fil : c’est celui du panneau, pas celui du canal", async () => {
    const inChannel = show("main");
    const inPanel = show("rhs");
    await settle(goToMessage(ROOM, ROOT, ROOT));
    expect(inPanel.classList.contains("found")).toBe(true);
    expect(inChannel.classList.contains("found")).toBe(false);
  });

  it("le serveur ne rend pas le message : c’est dit, et le fil reste ouvert, sans signaler celui du panneau (#1819)", async () => {
    const inPanel = show("rhs");
    refused = true;
    await settle(goToMessage(ROOM, ROOT), 600);
    expect(focused).toEqual([ROOT]);
    expect(getState().toast).toMatch(/^Impossible d’aller à ce message\s: message introuvable$/);
    expect(inPanel.classList.contains("found")).toBe(false);
    expect(document.activeElement).toBe(document.body);
    expect(getState()).toMatchObject({ channelId: ROOM, rhs: { kind: "thread", roomId: ROOM, rootId: ROOT } });
  });

  it("canal quitté pendant l’attente : le refus ne se dit pas dans le nouveau (#1819)", async () => {
    refused = true;
    const going = goToMessage(ROOM, ROOT);
    await vi.advanceTimersByTimeAsync(100);
    expect(focused).toEqual([ROOT]);
    await settle(openChannel(OTHER, true));
    await settle(going, 600);
    expect(getState()).toMatchObject({ channelId: OTHER, toast: null });
  });
});
