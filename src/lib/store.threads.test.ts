// « Fils de discussion » (#517) : un fil connu par les messages d'un canal reste dans la liste
// quand le canal se rouvre. Le moteur ne garde en mémoire que les derniers messages d'un canal
// fermé : rouvert (un clic sur un fil de la liste y mène), il renvoie une fenêtre plus courte,
// où la racine du fil peut manquer. Ici, un faux moteur envoie ces fenêtres au store.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Backend, BackendEvents, Channel, Message, ThreadFollow } from "./types";

const ROOM = "!canal:exemple.org";

/** Ce que le store a branché sur le faux moteur. */
let events: BackendEvents | null = null;
let channels: Channel[] = [];
/** Salons demandés pour « Tous les fils ». */
const demandes: string[][] = [];
let panne = false;
/** Le fil de chaque message, comme le moteur le lit. */
let filDe: Record<string, string> = {};
/** Choix de suivre un fil, tels que le moteur les garde (#1773). */
let suivis: ThreadFollow[] = [];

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
        threadFollows: async () => suivis,
        threadFollow: async (roomId: string, rootId: string, followed: boolean) => {
          if (panne) throw new Error("serveur absent");
          suivis = [{ roomId, rootId, followed }, ...suivis.filter((f) => f.rootId !== rootId)];
          return suivis;
        },
        savedMessages: async () => [],
      } as Record<string, unknown>,
      { get: (target, name: string) => (name in target ? target[name] : async () => undefined) },
    ) as unknown as Backend,
}));

const {
  enterDemo,
  followsThread,
  followThread,
  getState,
  goToMessage,
  hasOtherReplies,
  knownThreads,
  markCurrentRead,
  openChannel,
  openPermalink,
  searchAllThreads,
  selectTeam,
  setChannelUnread,
  setState,
  teamsWithUnreadThreads,
  threadRoomsMissing,
  unreadIn,
  unreadThreadCount,
} = await import("./store");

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

  // Le canal reste « lu » quand seul un fil attend (#502) : la pastille ne compte que « Mes fils »
  // (#515). Ce que la liste des canaux en dit : voir plus bas (#1740).
  it("une réponse dans un fil où l'on n'a pas participé n'entre pas dans la pastille de « Fils de discussion »", () => {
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

  // L'heure d'une réponse est celle du serveur : sur un poste qui retarde, elle est à venir.
  it("un fil lu l'est jusqu'à sa dernière réponse connue, même sur un poste qui retarde (#1928)", async () => {
    const suite = Date.now() + 9 * 3_600_000;
    const liste = (latestTs: number) =>
      events?.participatedThreads({
        items: [{ roomId: ROOM, root: { ...own, thread: thread(1, latestTs) }, unread: true }],
        loading: false,
        missing: [],
      });
    liste(suite);
    expect(unreadThreadCount(getState())).toBe(1);

    setState({ rhs: { kind: "thread", roomId: ROOM, rootId: "$racine-moi" } });
    markCurrentRead();
    await vi.advanceTimersByTimeAsync(1_000);
    expect(unreadThreadCount(getState())).toBe(0);

    // Une réponse de plus : il est à lire de nouveau.
    setState({ rhs: null });
    liste(suite + 1);
    expect(unreadThreadCount(getState())).toBe(1);
  });

  it("une réponse lue dans le fil ouvert reste lue quand la liste des fils la donne après coup (#1932)", async () => {
    const suite = Date.now() + 9 * 3_600_000;
    const liste = (latestTs: number) =>
      events?.participatedThreads({
        items: [{ roomId: ROOM, root: { ...own, thread: thread(2, latestTs) }, unread: true }],
        loading: false,
        missing: [],
      });
    setState({ rhs: { kind: "thread", roomId: ROOM, rootId: "$racine-moi" } });
    events?.timeline({ roomId: ROOM, threadRoot: "$racine-moi", items: [own, message("$reponse", suite)], atStart: true });
    await vi.advanceTimersByTimeAsync(1_000);

    liste(suite);
    expect(unreadThreadCount(getState())).toBe(0);

    // Une réponse plus récente que tout ce qui est affiché : il est à lire de nouveau.
    setState({ rhs: null });
    liste(suite + 1);
    expect(unreadThreadCount(getState())).toBe(1);
  });
});

describe("canal marqué pour les réponses d'un fil où l'on n'a pas participé (#1740)", () => {
  const AUTRE = "!autre:exemple.org";
  const FIL = "$fil-autre";
  let focus = true;

  /** Le moteur donne l'heure de la dernière réponse non lue du fil, dans un canal que l'on ne regarde pas. */
  const reponse = (ts: number, over: Partial<Channel> = {}) =>
    events?.rooms({
      teams: [],
      channels: [
        channel(),
        channel({ id: AUTRE, name: "autre", order: 1, unreadThreads: [FIL], unreadThreadTs: { [FIL]: ts }, ...over }),
      ],
      sections: [],
      sectionOrder: [],
    });
  const canal = () => getState().channels.find((c) => c.id === AUTRE)!;
  const marque = () => hasOtherReplies(getState(), canal());

  beforeEach(async () => {
    focus = true;
    suivis = [];
    vi.useFakeTimers();
    vi.stubGlobal("window", globalThis);
    vi.stubGlobal("document", { hasFocus: () => focus });
    channels = [channel()];
    const started = enterDemo();
    await vi.advanceTimersByTimeAsync(2_000);
    await started;
    await openChannel(ROOM, true);
  });

  afterEach(() => {
    vi.clearAllTimers();
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  it("marqué, sans devenir non lu ; ouvrir le canal efface la marque, pas le fil à lire", async () => {
    reponse(1_000);
    expect(marque()).toBe(true);
    expect(canal()).toMatchObject({ unread: false, mentions: 0 });
    expect(unreadThreadCount(getState())).toBe(0);

    await openChannel(AUTRE, true);
    expect(marque()).toBe(false);
    expect(canal().unreadThreads).toEqual([FIL]);

    // On quitte le canal : la marque ne revient pas pour la même réponse, mais pour la suivante.
    await openChannel(ROOM, true);
    reponse(1_000);
    expect(marque()).toBe(false);
    reponse(2_000);
    expect(marque()).toBe(true);
  });

  it("réponse arrivée dans le canal ouvert : vue s'il est sous les yeux, sinon au retour sur la fenêtre", async () => {
    await openChannel(AUTRE, true);
    reponse(1_000);
    expect(marque()).toBe(false);
    focus = false;
    reponse(2_000);
    expect(marque()).toBe(true);
    focus = true;
    markCurrentRead();
    expect(marque()).toBe(false);
  });

  it("fil suivi sans y écrire : dans « Mes fils » et sa pastille, sans marque ; plus suivi, il se tait (#1773)", async () => {
    reponse(1_000);
    expect(marque()).toBe(true);
    expect(followsThread(getState(), AUTRE, FIL)).toBe(false);

    await followThread(AUTRE, FIL, true);
    expect(followsThread(getState(), AUTRE, FIL)).toBe(true);
    expect(marque()).toBe(false);
    // Le moteur trouve ensuite le fil, que le serveur ne rend pas avec ceux où l'on a participé.
    const racine = message(FIL, 100, { thread: thread(2, 1_000) });
    events?.participatedThreads({ items: [{ roomId: AUTRE, root: racine, unread: true }], loading: false });
    expect(unreadThreadCount(getState())).toBe(1);

    await followThread(AUTRE, FIL, false);
    expect(unreadThreadCount(getState())).toBe(0);
    expect(knownThreads(getState(), "mine")).toEqual([]);
    reponse(2_000);
    expect(marque()).toBe(false);

    // Choisi de nouveau sur un autre appareil.
    events?.threadFollows([{ roomId: AUTRE, rootId: FIL, followed: true }]);
    expect(unreadThreadCount(getState())).toBe(1);
  });

  it("fil où l'on a écrit : suivi sans rien choisir ; le refus du serveur remet le choix d'avant (#1773)", async () => {
    reponse(1_000);
    const racine = message(FIL, 100, { own: true, thread: thread(2, 1_000) });
    events?.participatedThreads({ items: [{ roomId: AUTRE, root: racine, unread: true }], loading: false });
    expect(followsThread(getState(), AUTRE, FIL)).toBe(true);

    expect(unreadThreadCount(getState())).toBe(1);
    panne = true;
    const choix = followThread(AUTRE, FIL, false);
    expect(unreadThreadCount(getState())).toBe(0);
    await choix;
    await vi.advanceTimersByTimeAsync(0);
    panne = false;
    expect(getState().toast).toMatch(/^Votre choix n’a pas été enregistré/);
    expect(unreadThreadCount(getState())).toBe(1);
  });

  it("« Marquer comme lu » l'efface, et « Tout marquer comme lu » compte le canal", async () => {
    reponse(1_000, { section: "s" });
    expect(unreadIn(getState(), "s").map((c) => c.id)).toEqual([AUTRE]);
    await setChannelUnread(AUTRE, false);
    expect(marque()).toBe(false);
    expect(unreadIn(getState(), "s")).toEqual([]);
  });

  it("rien en sourdine, ni pour une invitation, ni sans réponse datée", () => {
    reponse(1_000, { notify: "mute" });
    expect(marque()).toBe(false);
    reponse(1_000, { invited: true });
    expect(marque()).toBe(false);
    reponse(1_000, { unreadThreadTs: {} });
    expect(marque()).toBe(false);
  });

  it("rien pour un de nos fils, que « Fils de discussion » compte ; ni avant de savoir lesquels sont les nôtres", () => {
    setState({ participatedKnown: false });
    reponse(1_000);
    expect(marque()).toBe(false);
    setState({ participatedKnown: true });
    expect(marque()).toBe(true);
    const racine = message(FIL, 100, { thread: thread(2, 1_000) });
    events?.participatedThreads({ items: [{ roomId: AUTRE, root: racine, unread: true }], loading: false });
    expect(marque()).toBe(false);
    expect(unreadThreadCount(getState())).toBe(1);
  });
});
