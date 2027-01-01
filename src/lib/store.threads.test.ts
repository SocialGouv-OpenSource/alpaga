// « Fils de discussion » (#517) : un fil connu par les messages d'un canal reste dans la liste
// quand le canal se rouvre. Le moteur ne garde en mémoire que les derniers messages d'un canal
// fermé : rouvert (un clic sur un fil de la liste y mène), il renvoie une fenêtre plus courte,
// où la racine du fil peut manquer. Ici, un faux moteur envoie ces fenêtres au store.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Backend, BackendEvents, Channel, Message } from "./types";

const ROOM = "!canal:exemple.org";

/** Ce que le store a branché sur le faux moteur. */
let events: BackendEvents | null = null;
let channels: Channel[] = [];

vi.mock("./demo", () => ({
  // Un moteur qui ne répond rien de lui-même : l'essai envoie ses événements à la main.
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
      } as Record<string, unknown>,
      { get: (target, name: string) => (name in target ? target[name] : async () => undefined) },
    ) as unknown as Backend,
}));

const { enterDemo, getState, knownThreads, unreadThreadCount } = await import("./store");

const channel = (over: Partial<Channel> = {}): Channel => ({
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
  ...over,
});

const message = (eventId: string, ts: number, over: Partial<Message> = {}): Message => ({
  id: eventId,
  eventId,
  sender: "@alice:exemple.org",
  senderName: "Alice",
  senderAvatar: null,
  ts,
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
  ...over,
});

const thread = (count: number, latestTs: number) => ({ count, latestTs, latestSender: "Bob" });
/** Le moteur envoie les messages chargés du canal. */
const loaded = (items: Message[]) => events?.timeline({ roomId: ROOM, threadRoot: null, items, atStart: false });
const shown = (filter: "mine" | "all") => knownThreads(getState(), filter).map((t) => t.root.eventId);

describe("fils connus par les canaux ouverts (#517)", () => {
  beforeEach(async () => {
    vi.useFakeTimers();
    vi.stubGlobal("window", globalThis);
    vi.stubGlobal("document", { hasFocus: () => true });
    channels = [channel()];
    const started = enterDemo();
    await vi.advanceTimersByTimeAsync(2_000);
    await started;
  });

  afterEach(() => {
    vi.clearAllTimers();
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  // Fil d'un autre, sans participation ; fil lancé par soi, que la liste du serveur n'a pas
  // (encore) donné.
  const others = message("$racine-autre", 100, { thread: thread(2, 5_000) });
  const own = message("$racine-moi", 200, { own: true, thread: thread(1, 4_000) });
  const recent = [message("$m3", 300), message("$m4", 400)];

  it("le canal rouvert sur une fenêtre plus courte : ses fils restent dans la liste", () => {
    loaded([others, own, ...recent]);
    expect(shown("all")).toEqual(["$racine-autre", "$racine-moi"]);
    expect(shown("mine")).toEqual(["$racine-moi"]);

    // Clic sur un fil de la liste : le canal se rouvre sur ses derniers messages seulement.
    loaded(recent);
    expect(shown("all")).toEqual(["$racine-autre", "$racine-moi"]);
    expect(shown("mine")).toEqual(["$racine-moi"]);
  });

  it("le résumé d'un fil suit ce que le canal en montre ; il reste tel quel quand la racine n'est plus chargée", () => {
    loaded([others, ...recent]);
    loaded([{ ...others, thread: thread(3, 6_000) }, ...recent]);
    loaded(recent);
    expect(knownThreads(getState(), "all")[0]?.root.thread).toMatchObject({ count: 3, latestTs: 6_000 });
  });

  it("une racine revenue sans fil (message supprimé) sort de la liste", () => {
    loaded([others, own, ...recent]);
    loaded([{ ...others, thread: null, body: "" }, own, ...recent]);
    expect(shown("all")).toEqual(["$racine-moi"]);
  });

  it("les fils d'un salon quitté sortent de la liste", () => {
    loaded([others, own, ...recent]);
    loaded(recent);
    events?.rooms({ teams: [], channels: [], sections: [], sectionOrder: [] });
    expect(shown("all")).toEqual([]);
  });

  // Constat de #1740 : le moteur laisse le canal « lu » quand seul un fil attend (#502), et la
  // pastille de « Fils de discussion » ne compte que « Mes fils » (#515). Un fil où l'on n'a pas
  // participé n'est donc signalé nulle part tant qu'on n'ouvre pas son canal.
  it("une réponse dans un fil où l'on n'a pas participé n'est comptée nulle part", () => {
    const update = (unreadThreads: string[]) =>
      events?.rooms({ teams: [], channels: [channel({ unreadThreads })], sections: [], sectionOrder: [] });

    update(["$racine-autre"]);
    expect(unreadThreadCount(getState())).toBe(0);

    // Canal ouvert : le fil se voit dans « Tous les fils », à lire, mais la pastille reste à zéro.
    loaded([others, own, ...recent]);
    expect(knownThreads(getState(), "all").find((t) => t.root.eventId === "$racine-autre")?.fresh).toBe(true);
    expect(unreadThreadCount(getState())).toBe(0);

    // Le même état pour un fil lancé par soi : la pastille compte.
    update(["$racine-autre", "$racine-moi"]);
    expect(unreadThreadCount(getState())).toBe(1);
  });
});
