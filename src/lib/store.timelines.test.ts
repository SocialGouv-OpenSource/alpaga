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
/** Ce que la page a demandé au moteur, dans l'ordre. */
const asked: string[] = [];
/** Messages cherchés à l'écran. */
const looked: string[] = [];
/** Le moteur refuse d'ouvrir un canal. */
let refused = false;
/** Le serveur est en panne quand le canal s’ouvre autour d’un message. */
let down = false;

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
          asked.push("open");
          if (refused) throw new Error("salon introuvable");
          if (!shownByEngine.has(roomId)) shownByEngine.set(roomId, WINDOW);
          setTimeout(() => emit(roomId), 10);
        },
        timelineClose: async (roomId: string) => {
          shownByEngine.delete(roomId);
        },
        timelinePaginate: async (roomId: string) => {
          asked.push("paginate");
          shownByEngine.set(roomId, Math.min((shownByEngine.get(roomId) ?? 0) + PAGE, HISTORY));
          emit(roomId);
          return shownByEngine.get(roomId) === HISTORY;
        },
        // Le canal s'ouvre autour du message visé : dix avant, dix après.
        timelineFocus: async (roomId: string, eventId: string) => {
          asked.push("focus");
          if (down) {
            await new Promise((resolve) => setTimeout(resolve, 200));
            throw "le serveur ne répond pas. Réessayez dans un moment.";
          }
          const at = Number(eventId.slice(eventId.lastIndexOf("/") + 1));
          const items = Array.from({ length: 21 }, (_, i) => message(roomId, at - 10 + i));
          setTimeout(() => {
            // Fermé entre-temps, le canal ne s'ouvre pas autour du message (#1555).
            if (!shownByEngine.has(roomId)) return;
            events?.timeline({ roomId, threadRoot: null, items, atStart: false, focus: { eventId, atEnd: false } });
          }, 10);
        },
        eventAt: async (roomId: string, day: number) => `$${roomId}/${day - 1_000}`,
      } as Record<string, unknown>,
      { get: (target, name: string) => (name in target ? target[name] : async () => undefined) },
    ) as unknown as Backend,
}));

const { enterDemo, getState, goToDate, goToMessage, loadOlder, openChannel, openPanel, openThread, selectTeam, setState } =
  await import("./store");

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
    vi.stubGlobal("document", { hasFocus: () => true, querySelector: (selector: string) => (looked.push(selector), null) });
    vi.stubGlobal("CSS", { escape: (text: string) => text });
    shownByEngine.clear();
    looked.length = 0;
    refused = false;
    down = false;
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

  /** Le moteur dit qui écrit dans un canal ; la ligne « … écrit » du canal, telle que la page la tient. */
  const write = (roomId: string, ...names: string[]) => events?.typing({ roomId, names });
  const writers = (roomId: string) => getState().typing[roomId] ?? [];

  it("rouvert : qui écrivait au départ n'y écrit plus, qui écrit maintenant s'affiche (#1614)", async () => {
    await open(LONG);
    write(LONG, "Alice");
    expect(writers(LONG)).toEqual(["Alice"]);
    await open(others[0]);
    // Parti juste avant la fermeture, reçu après.
    write(LONG, "Alice");
    const reopening = openChannel(LONG, true);
    expect(writers(LONG)).toEqual([]);
    await vi.advanceTimersByTimeAsync(100);
    await reopening;
    expect(writers(LONG)).toEqual([]);
    write(LONG, "Bob");
    expect(writers(LONG)).toEqual(["Bob"]);
  });

  it("revenu aux messages récents : qui écrivait avant n'y écrit plus (#1614)", async () => {
    await leaveLong();
    await settle(goToMessage(LONG, `$${LONG}/100`));
    const { backToLive } = await import("./store");
    const returning = backToLive(LONG);
    // Reçu pendant que le moteur ferme le canal.
    write(LONG, "Alice");
    await settle(returning);
    expect(writers(LONG)).toEqual([]);
  });

  it("équipe sans canal, le moteur tient toujours le canal ouvert : la fin d'une saisie compte (#1614)", async () => {
    await open(LONG);
    write(LONG, "Alice");
    selectTeam("equipe-vide");
    write(LONG);
    await open(LONG);
    expect(writers(LONG)).toEqual([]);
  });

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

  /** Le canal est remonté jusqu'au début, puis quitté : la page en garde tous les messages. */
  async function leaveLong() {
    await open(LONG);
    await scrollToStart(LONG);
    await open(others[0]);
    asked.length = 0;
  }

  /** Le moteur a eu le temps de répondre à tout. */
  async function settle(running: Promise<unknown>) {
    await vi.advanceTimersByTimeAsync(6_000);
    return running;
  }

  it("aller à un ancien message gardé d'un canal quitté : il est là quand le moteur a répondu", async () => {
    await leaveLong();
    await settle(goToMessage(LONG, `$${LONG}/100`));
    expect(numbers(LONG)).toContain(100);
  });

  it("aller à une date dans un canal quitté : le premier message de ce jour est là quand le moteur a répondu", async () => {
    await leaveLong();
    expect(await settle(goToDate(LONG, 1_100))).toBeNull();
    expect(numbers(LONG)).toContain(100);
  });

  it("rouvert après un autre canal : ses derniers messages gardés, jamais plus, jusqu'à la réponse du moteur (#1489)", async () => {
    await leaveLong();
    expect(numbers(LONG)).toHaveLength(HISTORY);
    const reopening = openChannel(LONG, true);
    expect(numbers(LONG)).toHaveLength(TIMELINE_TAIL);
    expect(consecutiveToEnd(numbers(LONG))).toBe(true);
    // Rien ne se charge plus haut avant cette réponse.
    await loadOlder(LONG, null);
    expect(asked).toEqual(["open"]);
    await vi.advanceTimersByTimeAsync(100);
    await reopening;
    expect(numbers(LONG)).toHaveLength(WINDOW);
    await scrollToStart(LONG);
    expect(numbers(LONG)).toEqual(Array.from({ length: HISTORY }, (_, i) => i));
  });

  it("rouvert alors qu'il est déjà ouvert : tout l'historique remonté reste affiché (#1489)", async () => {
    await open(LONG);
    await scrollToStart(LONG);
    const reopening = openChannel(LONG, true);
    expect(numbers(LONG)).toHaveLength(HISTORY);
    expect(getState().timelines[LONG]?.loading).toBe(false);
    await vi.advanceTimersByTimeAsync(100);
    await reopening;
    expect(numbers(LONG)).toHaveLength(HISTORY);
  });

  it("rouvert après une équipe sans canal, que le moteur n'a pas vue passer : rien n'est raccourci (#1489)", async () => {
    await open(LONG);
    await scrollToStart(LONG);
    // L'équipe n'a aucun canal : plus de canal affiché, mais le moteur tient toujours le premier ouvert.
    selectTeam("equipe-vide");
    expect(getState().channelId).toBeNull();
    const reopening = openChannel(LONG, true);
    expect(numbers(LONG)).toHaveLength(HISTORY);
    await vi.advanceTimersByTimeAsync(100);
    await reopening;
    expect(numbers(LONG)).toHaveLength(HISTORY);
  });

  it("le moteur refuse de le rouvrir : l'erreur s'affiche, et une nouvelle ouverture repart de zéro (#1489)", async () => {
    await leaveLong();
    refused = true;
    await open(LONG);
    expect(getState().timelines[LONG]).toMatchObject({ loading: false, error: "salon introuvable" });
    refused = false;
    await open(LONG);
    expect(getState().timelines[LONG]?.error).toBeUndefined();
    expect(numbers(LONG)).toHaveLength(WINDOW);
  });

  it("aller à un message gardé que le moteur ne renvoie pas : le canal s'ouvre autour de lui (#1501)", async () => {
    await leaveLong();
    // Parmi les derniers messages gardés, mais plus haut que ceux du moteur.
    const target = HISTORY - TIMELINE_TAIL + 5;
    await settle(goToMessage(LONG, `$${LONG}/${target}`));
    expect(numbers(LONG)).toContain(target);
    expect(asked).toEqual(["open", "focus"]);
  });

  it("aller à une date gardée que le moteur ne renvoie pas : le canal s'ouvre autour d'elle (#1501)", async () => {
    await leaveLong();
    const target = HISTORY - TIMELINE_TAIL + 5;
    expect(await settle(goToDate(LONG, 1_000 + target))).toBeNull();
    expect(numbers(LONG)).toContain(target);
    expect(asked).toEqual(["open", "focus"]);
  });

  it("au bureau, le panneau ouvert reste quand on va à un message ; c'est au téléphone seul qu'il se ferme (#1538)", async () => {
    await open(LONG);
    openPanel("saved");
    await settle(goToMessage(LONG, `$${LONG}/${HISTORY - 3}`));
    expect(getState().rhs?.kind).toBe("saved");
    expect(getState().channelId).toBe(LONG);
  });

  it("aller à un message récent : le canal reste au direct (#1501)", async () => {
    await leaveLong();
    await settle(goToMessage(LONG, `$${LONG}/${HISTORY - 3}`));
    expect(asked).toEqual(["open"]);
    expect(getState().timelines[LONG]?.focus ?? null).toBeNull();
  });

  it("canal quitté avant la réponse du moteur : il ne s'ouvre pas autour du message (#1501)", async () => {
    await leaveLong();
    const going = goToMessage(LONG, `$${LONG}/100`);
    await vi.advanceTimersByTimeAsync(1);
    void openChannel(others[1], true);
    await settle(going);
    expect(getState().channelId).toBe(others[1]);
    expect(asked).not.toContain("focus");
  });

  it("fil dont on quitte le canal avant qu'il s'ouvre : il ne s'affiche pas à côté du nouveau canal (#1555)", async () => {
    await leaveLong();
    const opening = openThread(LONG, `$${LONG}/100`);
    void openChannel(others[1], true);
    await settle(opening);
    expect(getState().channelId).toBe(others[1]);
    expect(getState().rhs).toBeNull();
    // Un seul canal ouvert de plus, et pas de fil.
    expect(asked).toEqual(["open", "open"]);
  });

  it("canal changé pendant la recherche d'une date : on reste où l'on est (#1555)", async () => {
    await leaveLong();
    const going = goToDate(LONG, 1_100);
    void openChannel(others[1], true);
    expect(await settle(going)).toBeNull();
    expect(getState().channelId).toBe(others[1]);
    expect(asked).toEqual(["open"]);
  });

  it.each([
    ["un message", () => goToMessage(LONG, `$${LONG}/100`)],
    ["une date", () => goToDate(LONG, 1_100)],
  ])("canal quitté pendant qu'il s'ouvre autour d'%s : plus rien ne se cherche à l'écran (#1555)", async (_, go) => {
    await open(LONG);
    asked.length = 0;
    const going = go();
    while (!asked.includes("focus")) await Promise.resolve();
    void openChannel(others[1], true);
    await settle(going);
    expect(getState().channelId).toBe(others[1]);
    expect(looked).toEqual([]);
  });

  it.each([
    ["un message", () => goToMessage(LONG, `$${LONG}/100`).then(() => getState().toast)],
    ["une date", () => goToDate(LONG, 1_100)],
  ])("serveur en panne en allant à %s : la raison se dit, et rien si l'on a quitté le canal (#1611)", async (_, go) => {
    await open(LONG);
    down = true;
    const told = await settle(go());
    expect(told).toMatch(/^Impossible d’aller à (ce message|cette date)\u00a0: le serveur ne répond pas\./);
    expect(told).not.toContain("introuvable");
    setState({ toast: null });

    asked.length = 0;
    const going = go();
    while (!asked.includes("focus")) await Promise.resolve();
    void openChannel(others[1], true);
    expect(await settle(going)).toBeNull();
    expect(getState().toast).toBeNull();
  });
});
