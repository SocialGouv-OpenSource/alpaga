// @vitest-environment jsdom
//
// Canal rouvert (#1489) : la page montre ses derniers messages gardés, puis ceux du moteur. Le
// repère « Nouveaux messages » (#358) se cherche dans la réponse du moteur, pas avant, et rien ne
// se charge plus haut tant que le canal n'y est pas ouvert. Données fictives uniquement.

import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TIMELINE_TAIL } from "../lib/timelines";
import type { Backend, BackendEvents, Channel, Message } from "../lib/types";

// jsdom n'a ni `matchMedia`, que des modules lisent dès leur chargement, ni mise en page : la
// conversation a ici une hauteur fixe, pour ne pas se croire toujours en haut.
vi.hoisted(() => {
  window.matchMedia = (query: string) =>
    ({ matches: false, media: query, addEventListener() {}, removeEventListener() {} }) as unknown as MediaQueryList;
  Object.defineProperty(HTMLElement.prototype, "scrollHeight", { get: () => 10_000 });
  Element.prototype.scrollIntoView = () => {};
});

const LONG = "!long:exemple.org";
const OTHER = "!autre:exemple.org";
/** Messages d'un canal qui vient d'être ouvert, puis de chaque remontée. */
const WINDOW = 50;
const PAGE = 40;
/** Une seule remontée atteint le début : plus que les messages gardés, sans rien de trop à dessiner. */
const HISTORY = WINDOW + PAGE;
/** Le moteur met un moment à répondre. */
const DELAY = 200;

let events: BackendEvents | null = null;
let channels: Channel[] = [];
const total = new Map<string, number>();
const shownByEngine = new Map<string, number>();
/** Premier message après la dernière position lue. */
let firstUnread: number | null = null;
let pages = 0;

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

function emit(roomId: string) {
  const last = total.get(roomId) ?? 0;
  const count = Math.min(shownByEngine.get(roomId) ?? 0, last);
  const items = Array.from({ length: count }, (_, i) => message(roomId, last - count + i));
  const marker = roomId === LONG && firstUnread !== null ? `${LONG}/${firstUnread}` : null;
  const readMarker = items.some((m) => m.id === marker) ? marker : null;
  events?.timeline({ roomId, threadRoot: null, items, atStart: count === last, readMarker });
}

vi.mock("../lib/demo", () => ({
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
        savedList: async () => [],
        avatarSrc: () => null,
        timelineOpen: async (roomId: string) => {
          setTimeout(() => {
            if (!shownByEngine.has(roomId)) shownByEngine.set(roomId, WINDOW);
            emit(roomId);
          }, DELAY);
        },
        timelineClose: async (roomId: string) => {
          shownByEngine.delete(roomId);
        },
        timelinePaginate: async (roomId: string) => {
          if (!shownByEngine.has(roomId)) throw new Error("canal pas encore ouvert");
          pages++;
          shownByEngine.set(roomId, shownByEngine.get(roomId)! + PAGE);
          emit(roomId);
          return shownByEngine.get(roomId)! >= total.get(roomId)!;
        },
      } as Record<string, unknown>,
      { get: (target, name: string) => (name in target ? target[name] : async () => undefined) },
    ) as unknown as Backend,
}));

const { enterDemo, getState, loadOlder, openChannel } = await import("../lib/store");
const { Main } = await import("./Main");

const channel = (id: string, over: Partial<Channel> = {}): Channel =>
  ({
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
    ...over,
  }) as Channel;

let container: HTMLDivElement;
let root: Root;

const wait = (ms: number) => act(async () => void (await vi.advanceTimersByTimeAsync(ms)));
const rows = () => [...container.querySelectorAll<HTMLElement>(".msg[data-id]")].map((el) => el.dataset.id);
/** Le message juste après le repère « Nouveaux messages », s'il est affiché. */
const marked = () => container.querySelector(".new-line")?.parentElement?.querySelector<HTMLElement>(".msg[data-id]")?.dataset.id;

async function open(roomId: string) {
  await act(async () => void openChannel(roomId, true));
}

beforeEach(async () => {
  (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
  vi.useFakeTimers();
  shownByEngine.clear();
  total.set(LONG, HISTORY).set(OTHER, 10);
  firstUnread = null;
  channels = [channel(LONG), channel(OTHER)];
  container = document.createElement("div");
  document.body.append(container);
  root = createRoot(container);
  const started = enterDemo();
  await wait(3_000);
  await started;
  await act(async () => root.render(<Main />));
  // Le canal est remonté jusqu'au début, puis quitté.
  await open(LONG);
  await wait(1_000);
  for (let i = 0; i < 10 && !getState().timelines[LONG]?.atStart; i++) await act(() => loadOlder(LONG, null));
  expect(rows()).toHaveLength(HISTORY);
  await open(OTHER);
  await wait(1_000);
  pages = 0;
});

afterEach(() => {
  act(() => root.unmount());
  container.remove();
  vi.clearAllTimers();
  vi.useRealTimers();
});

/** `count` messages arrivent pendant qu'on est ailleurs. */
async function arrive(count: number) {
  firstUnread = HISTORY;
  total.set(LONG, HISTORY + count);
  channels = [channel(LONG, { unread: true, unreadCount: count }), channel(OTHER)];
  await act(async () => events?.rooms({ teams: [], channels, sections: [], sectionOrder: [] }));
}

describe("canal rouvert après une longue remontée (#1489)", () => {
  it("jamais plus que ses derniers messages dessinés avant la réponse du moteur", async () => {
    let most = 0;
    const observer = new MutationObserver(() => (most = Math.max(most, rows().length)));
    observer.observe(container, { childList: true, subtree: true });
    await open(LONG);
    expect(rows()).toHaveLength(TIMELINE_TAIL);
    await wait(1_000);
    observer.disconnect();
    expect(rows()).toHaveLength(WINDOW);
    expect(most).toBe(TIMELINE_TAIL);
  });

  it("plus de non-lus que de messages gardés : rien ne se charge avant la réponse, puis une page suffit", async () => {
    await arrive(60);
    await open(LONG);
    await wait(DELAY / 2);
    expect(pages).toBe(0);
    expect(marked()).toBeUndefined();
    await wait(2_000);
    expect(marked()).toBe(`${LONG}/${HISTORY}`);
    expect(pages).toBe(1);
    expect(getState().toast).toBeNull();
    expect(getState().timelines[LONG]?.error).toBeUndefined();
  });

  it("moins de non-lus que de messages du moteur : le repère au premier nouveau, sans rien charger", async () => {
    await arrive(5);
    await open(LONG);
    await wait(2_000);
    expect(marked()).toBe(`${LONG}/${HISTORY}`);
    expect(pages).toBe(0);
  });
});
