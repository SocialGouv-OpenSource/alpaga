// Fils raccourcis (#703) : un canal quitté depuis longtemps ne garde que ses derniers messages
// dans la page. Rouvert, il s'affiche tout de suite avec eux, puis le moteur renvoie son état,
// et l'historique se remonte jusqu'au début, sans trou ni doublon. Ici, un faux moteur fait comme
// le vrai : un canal ouvert montre ses derniers messages, chaque remontée en ajoute de plus
// anciens, et un canal fermé est oublié.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { RECENT_TIMELINES, TIMELINE_TAIL } from "./timelines";
import type { Backend, BackendEvents, Channel, Message } from "./types";

const LONG = "!long:exemple.org";
const HISTORY = 300;
/** Messages d'un canal qui vient d'être ouvert, puis de chaque remontée. */
const WINDOW = 20;
const PAGE = 40;

/** Ce que le store a branché sur le faux moteur. */
let events: BackendEvents | null = null;
let channels: Channel[] = [];
/** Messages montrés par le moteur, pour chaque canal ouvert. */
const shownByEngine = new Map<string, number>();

const message = (roomId: string, i: number): Message => ({
  id: `${roomId}/${i}`,
  eventId: `$${roomId}/${i}`,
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

/** Le moteur envoie les derniers `count` messages du canal, du plus ancien au plus récent. */
function emit(roomId: string) {
  const count = Math.min(shownByEngine.get(roomId) ?? 0, HISTORY);
  const items = Array.from({ length: count }, (_, i) => message(roomId, HISTORY - count + i));
  events?.timeline({ roomId, threadRoot: null, items, atStart: count === HISTORY });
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
        roomsSnapshot: async () => ({ teams: [], channels, sections: [], sectionOrder: [] }),
        threadsParticipated: async () => ({ items: [], loading: false }),
        savedMessages: async () => [],
        timelineOpen: async (roomId: string) => {
          if (!shownByEngine.has(roomId)) shownByEngine.set(roomId, WINDOW);
          setTimeout(() => emit(roomId), 10);
        },
        timelineClose: async (roomId: string) => {
          shownByEngine.delete(roomId);
        },
        timelinePaginate: async (roomId: string) => {
          shownByEngine.set(roomId, Math.min((shownByEngine.get(roomId) ?? 0) + PAGE, HISTORY));
          emit(roomId);
          return shownByEngine.get(roomId) === HISTORY;
        },
      } as Record<string, unknown>,
      { get: (target, name: string) => (name in target ? target[name] : async () => undefined) },
    ) as unknown as Backend,
}));

const { enterDemo, getState, loadOlder, openChannel } = await import("./store");

const channel = (id: string): Channel => ({
  id,
  teamIds: [],
  name: id.slice(1, id.indexOf(":")),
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
});

/** Les numéros des messages du canal dans la page. */
const numbers = (roomId: string) =>
  (getState().timelines[roomId]?.items ?? []).map((m) => Number(m.id.slice(m.id.lastIndexOf("/") + 1)));

/** Une suite sans trou ni doublon, jusqu'au dernier message. */
const consecutiveToEnd = (n: number[]) => n.length > 0 && n.every((x, i) => x === HISTORY - n.length + i);

describe("fils raccourcis, puis rouverts (#703)", () => {
  const others = Array.from({ length: RECENT_TIMELINES + 1 }, (_, i) => `!autre-${i}:exemple.org`);

  beforeEach(async () => {
    vi.useFakeTimers();
    vi.stubGlobal("window", globalThis);
    vi.stubGlobal("document", { hasFocus: () => true });
    shownByEngine.clear();
    channels = [LONG, ...others].map(channel);
    const started = enterDemo();
    await vi.advanceTimersByTimeAsync(2_000);
    await started;
  });

  afterEach(() => {
    vi.clearAllTimers();
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  async function open(roomId: string) {
    const opening = openChannel(roomId, true);
    await vi.advanceTimersByTimeAsync(100);
    await opening;
  }

  async function scrollToStart(roomId: string) {
    for (let i = 0; i < HISTORY / PAGE + 2 && !getState().timelines[roomId]?.atStart; i++) {
      await loadOlder(roomId, null);
    }
  }

  it("un canal raccourci se rouvre avec ses derniers messages, puis se remonte en entier", async () => {
    await open(LONG);
    await scrollToStart(LONG);
    expect(numbers(LONG)).toHaveLength(HISTORY);

    // Assez d'autres canaux visités : le premier n'est plus parmi les derniers.
    for (const other of others) await open(other);
    expect(numbers(LONG)).toHaveLength(TIMELINE_TAIL);
    expect(consecutiveToEnd(numbers(LONG))).toBe(true);
    expect(getState().timelines[LONG]?.atStart).toBe(false);
    // Les canaux les plus récents restent entiers.
    expect(numbers(others[others.length - 1])).toHaveLength(WINDOW);

    // Rouvert : ses derniers messages tout de suite, puis l'état du moteur.
    const reopening = openChannel(LONG, true);
    expect(consecutiveToEnd(numbers(LONG))).toBe(true);
    await vi.advanceTimersByTimeAsync(100);
    await reopening;
    expect(numbers(LONG)).toHaveLength(WINDOW);
    expect(consecutiveToEnd(numbers(LONG))).toBe(true);

    // L'historique se remonte jusqu'au début, sans trou ni doublon.
    await scrollToStart(LONG);
    expect(numbers(LONG)).toEqual(Array.from({ length: HISTORY }, (_, i) => i));
    expect(getState().timelines[LONG]?.atStart).toBe(true);
  });
});
