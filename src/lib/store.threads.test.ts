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
/** Salons demandés pour « Tous les fils ». */
const demandes: string[][] = [];
let panne = false;
/** Le fil de chaque message, comme le moteur le lit. */
let filDe: Record<string, string> = {};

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
        threadOf: async (_roomId: string, eventId: string) => filDe[eventId] ?? null,
        threadsAll: async (roomIds: string[]) => {
          demandes.push(roomIds);
          if (panne) throw new Error("moteur absent");
          return { items: [], loading: true, missing: [] };
        },
        savedMessages: async () => [],
      } as Record<string, unknown>,
      { get: (target, name: string) => (name in target ? target[name] : async () => undefined) },
    ) as unknown as Backend,
}));

const { enterDemo, getState, goToMessage, knownThreads, openChannel, openPermalink, searchAllThreads, threadRoomsMissing, selectTeam, setState, teamsWithUnreadThreads } = await import("./store");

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
    // Le message visé se cherche dans la page : il n’y en a pas ici.
    vi.stubGlobal("document", { hasFocus: () => true, querySelector: () => null });
    vi.stubGlobal("CSS", { escape: (text: string) => text });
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

  describe("un fil d'une autre équipe (#1643)", () => {
    const [A, B] = ["!equipe-a:exemple.org", "!equipe-b:exemple.org"];
    const LOIN = "!loin:exemple.org";
    const team = (id: string, name: string) => ({ id, name, avatar: null, memberCount: 2, canAddChannels: true });
    const root = message("$loin", 500, { own: true, thread: thread(1, 7_000) });

    // L'équipe A est ouverte ; un fil lancé par soi a une réponse non lue dans l'équipe B.
    beforeEach(async () => {
      events!.rooms({
        teams: [team(A, "A"), team(B, "B")],
        channels: [channel({ teamIds: [A] }), channel({ id: LOIN, name: "loin", teamIds: [B], unreadThreads: ["$loin"] })],
        sections: [],
        sectionOrder: [],
      });
      events!.participatedThreads({ items: [{ roomId: LOIN, root, unread: true }], loading: false });
      selectTeam(A);
      await vi.advanceTimersByTimeAsync(0);
      expect(getState()).toMatchObject({ teamId: A, channelId: ROOM });
      expect(shown("mine")).toEqual([]);
      expect([...teamsWithUnreadThreads(getState())]).toEqual([B]);
    });

    it("la notification ouvre son canal et passe à son équipe : le fil y est, non lu", async () => {
      events!.openRoom(LOIN, null);
      await vi.advanceTimersByTimeAsync(0);
      expect(getState()).toMatchObject({ teamId: B, channelId: LOIN, view: "channel" });
      expect(knownThreads(getState(), "mine")).toMatchObject([{ roomId: LOIN, fresh: true, root: { eventId: "$loin" } }]);
      expect([...teamsWithUnreadThreads(getState())]).toEqual([]);
    });

    it("« Tous les fils » : ceux que le serveur donne pour l'équipe ouverte, sans ouvrir ses canaux (#1644)", async () => {
      demandes.length = 0;
      void searchAllThreads([ROOM]);
      await vi.advanceTimersByTimeAsync(0);
      expect(demandes).toEqual([[ROOM]]);
      expect(getState().allThreadsLoading).toBe(true);

      const items = [
        { roomId: ROOM, root: others, unread: true },
        { roomId: LOIN, root: message("$ailleurs", 600, { thread: thread(1, 8_000) }), unread: true },
      ];
      events!.allThreads({ items, loading: false, missing: [LOIN] });
      expect(shown("all")).toEqual(["$racine-autre"]);
      expect(shown("mine")).toEqual([]);
      // Un fil où l'on n'a pas participé ne se dit pas non lu d'après cette liste.
      expect(knownThreads(getState(), "all")[0]?.fresh).toBe(false);

      // Ouvrir le canal n'ajoute rien.
      loaded([others, ...recent]);
      expect(shown("all")).toEqual(["$racine-autre"]);
      // Le canal refusé n'est pas dans l'équipe ouverte : rien à en dire ici.
      expect(threadRoomsMissing(getState(), "all")).toBe(0);
      selectTeam(B);
      expect(threadRoomsMissing(getState(), "all")).toBe(1);
      expect(threadRoomsMissing(getState(), "mine")).toBe(0);
    });

    it("« Tous les fils » : la demande qui échoue dit que ses canaux manquent, pas qu'il n'y a aucun fil (#1644)", async () => {
      panne = true;
      void searchAllThreads([ROOM]);
      expect(getState().allThreadsLoading).toBe(true);
      await vi.advanceTimersByTimeAsync(0);
      panne = false;
      expect(getState().allThreadsLoading).toBe(false);
      expect(threadRoomsMissing(getState(), "all")).toBe(1);
    });

    const ouvert = { teamId: B, channelId: LOIN, view: "channel", rhs: { kind: "thread", roomId: LOIN, rootId: "$loin" } };

    it("la notification d'une réponse ouvre son fil, à côté de son canal, depuis n'importe quelle vue (#1646)", async () => {
      events!.openRoom(LOIN, "$loin");
      await vi.advanceTimersByTimeAsync(0);
      expect(getState()).toMatchObject(ouvert);

      // Le même canal est déjà choisi, mais une autre vue est affichée : le canal revient.
      setState({ view: "threads", rhs: null });
      events!.openRoom(LOIN, "$loin");
      await vi.advanceTimersByTimeAsync(0);
      expect(getState()).toMatchObject(ouvert);
    });

    it("cliquée avant l'arrivée de la liste, au lancement, elle ouvre aussi le fil (#1646)", async () => {
      const { teams, channels } = getState();
      events!.rooms({ teams, channels: channels.filter((c) => c.id !== LOIN), sections: [], sectionOrder: [] });
      events!.openRoom(LOIN, "$loin");
      await vi.advanceTimersByTimeAsync(0);
      expect(getState()).toMatchObject({ channelId: ROOM, rhs: null });
      events!.rooms({ teams, channels, sections: [], sectionOrder: [] });
      await vi.advanceTimersByTimeAsync(0);
      expect(getState()).toMatchObject(ouvert);
    });

    it("d'un canal quitté depuis, ou du compte d'avant, elle n'ouvre rien ; d'une invitation, l'invitation (#1646)", async () => {
      const { teams, channels } = getState();
      const loin = channels.find((c) => c.id === LOIN)!;
      const liste = async (reste: Channel[]) => {
        events!.rooms({ teams, channels: reste, sections: [], sectionOrder: [] });
        await vi.advanceTimersByTimeAsync(0);
      };
      await liste(channels.filter((c) => c.id !== LOIN));
      events!.openRoom(LOIN, "$loin");
      await vi.advanceTimersByTimeAsync(0);
      expect(getState()).toMatchObject({ channelId: ROOM, rhs: null, modal: null });
      // Invité de nouveau, le canal ne s'ouvre pas de lui-même.
      await liste([...channels.filter((c) => c.id !== LOIN), { ...loin, invited: true }]);
      expect(getState()).toMatchObject({ channelId: ROOM, rhs: null });

      events!.openRoom(LOIN, "$loin");
      await vi.advanceTimersByTimeAsync(0);
      expect(getState()).toMatchObject({ channelId: LOIN, rhs: null });
    });

    it("un lien vers une réponse de fil ouvre le fil ; vers un message du canal, le canal (#1646)", async () => {
      const lien = async (eventId: string) => {
        openPermalink({ kind: "room", id: LOIN, eventId }, "");
        await vi.advanceTimersByTimeAsync(100);
      };
      filDe = { "$reponse": "$loin" };
      await lien("$reponse");
      expect(getState()).toMatchObject(ouvert);
      setState({ rhs: null });
      await lien("$message");
      expect(getState()).toMatchObject({ channelId: LOIN, view: "channel", rhs: null });
    });

    it("un autre canal choisi pendant qu'un lien cherche son fil : on y reste (#1646)", async () => {
      filDe = { "$reponse": "$loin" };
      openPermalink({ kind: "room", id: LOIN, eventId: "$reponse" }, "");
      void openChannel(ROOM, true);
      await vi.advanceTimersByTimeAsync(100);
      expect(getState()).toMatchObject({ channelId: ROOM, rhs: null });
    });

    it("un résultat de recherche ouvre le fil lui-même, dans son équipe", async () => {
      void goToMessage(LOIN, "$reponse", "$loin");
      await vi.advanceTimersByTimeAsync(0);
      expect(getState()).toMatchObject({ teamId: B, channelId: LOIN, rhs: { kind: "thread", roomId: LOIN, rootId: "$loin" } });
    });
  });
});
