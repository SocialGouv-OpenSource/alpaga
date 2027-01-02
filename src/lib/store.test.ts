// Logique du store, sans Tauri ni navigateur : équipes et canaux, fils et
// « Mes fils », messages chargés, sections, puis en mode démo un parcours, la
// confirmation avant de supprimer un message et le réglage des notifications
// d'un canal.
// Données fictives uniquement.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  announce,
  askDelete,
  byName,
  channelTitle,
  closeModal,
  confirmDelete,
  DEFAULT_SECTION_ORDER,
  enterDemo,
  firstTeam,
  getState,
  inTeam,
  knownThreads,
  teamsWithUnreadThreads,
  threadsTeam,
  unreadThreadCount,
  loadedMessages,
  notifyLevels,
  notifySaved,
  notifyScope,
  notifyTitle,
  openChannel,
  OTHER_TEAM,
  railTeams,
  ROOM_MENTION,
  roomMentionSaved,
  savedKey,
  sectionHome,
  sectionOrderOf,
  setConversationHidden,
  setNotifyMode,
  setRoomMentionIgnored,
  teamLabel,
  toggleSaved,
  type State,
  type TimelineState,
} from "./store";
import type { Channel, Message, Team } from "./types";

const channel = (over: Partial<Channel>): Channel => ({
  id: "!salon:exemple.org",
  teamIds: [],
  name: "salon",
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

const message = (over: Partial<Message>): Message => ({
  id: over.eventId ?? "local",
  eventId: null,
  sender: "@alice:example.org",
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
  ...over,
});

const timeline = (items: Message[]): TimelineState => ({ items, atStart: true, loading: false });
const team = (id: string, name: string): Team => ({ id, name, avatar: null, memberCount: 3, canAddChannels: true });
const state = (over: Partial<State>): State => ({ ...getState(), ...over });
const thread = (count: number, latestTs: number) => ({ count, latestTs, latestSender: "@bob:example.org" });

describe("équipes et canaux", () => {
  const projets = team("!projets:exemple.org", "Projets");
  const dm = channel({ id: "!dm:exemple.org", kind: "dm", name: "Bob", peer: "@bob:example.org" });
  const orphan = channel({ id: "!seul:exemple.org", name: "seul" });
  const inProjets = channel({ id: "!p:exemple.org", name: "suivi", teamIds: [projets.id] });

  it("sans espace, une seule colonne « Mes canaux »", () => {
    expect(railTeams([], [orphan]).map((t) => [t.id, t.name])).toEqual([[OTHER_TEAM, "Mes canaux"]]);
  });

  it("les canaux hors espace vont dans « Autres canaux », en tête ; les messages directs ne comptent pas", () => {
    expect(railTeams([projets], [inProjets, orphan]).map((t) => t.name)).toEqual(["Autres canaux", "Projets"]);
    expect(railTeams([projets], [inProjets, dm]).map((t) => t.name)).toEqual(["Projets"]);
  });

  it("au démarrage, le premier vrai espace", () => {
    expect(firstTeam(railTeams([projets], [inProjets, orphan]))?.id).toBe(projets.id);
  });

  it("un message direct est dans toutes les équipes, un canal dans la sienne", () => {
    expect(inTeam(dm, projets.id) && inTeam(dm, OTHER_TEAM)).toBe(true);
    expect([inTeam(inProjets, projets.id), inTeam(inProjets, OTHER_TEAM)]).toEqual([true, false]);
    expect([inTeam(orphan, projets.id), inTeam(orphan, OTHER_TEAM)]).toEqual([false, true]);
  });

  it("tri : « général » d'abord, puis par nom, sans tenir compte des accents ni de la casse, nombres compris", () => {
    const names = ["zèbre", "canal 10", "Général", "alpha", "canal 2", "Éco"];
    const sorted = names.map((name, i) => channel({ id: `!${i}:exemple.org`, name })).sort(byName);
    expect(sorted.map((c) => c.name)).toEqual(["Général", "alpha", "canal 2", "canal 10", "Éco", "zèbre"]);
  });

  describe("tri des noms en plusieurs parties (#1581)", () => {
    const sorted = (names: string[]) =>
      names.map((name, i) => channel({ id: `!${i}:exemple.org`, name })).sort(byName).map((c) => c.name);

    it("à chaque niveau : le canal parent, puis « Général », puis l'ordre alphabétique", () => {
      const order = [
        "Général",
        "Achats",
        "Projet",
        "Projet / Général",
        "Projet / Achats",
        "Projet / Équipe",
        "Projet / Équipe / Général",
        "Projet / Équipe / Budget",
        "Projet / Équipe - externes",
        "Zone",
      ];
      expect(sorted([...order].reverse())).toEqual(order);
      expect(sorted([6, 3, 9, 0, 8, 1, 5, 2, 7, 4].map((i) => order[i]))).toEqual(order);
    });

    it("avec ou sans espaces autour de « / », sans tenir compte des accents ni de la casse", () => {
      expect(sorted(["projet/Budget", "Projet / achats", "PROJET/GÉNÉRAL", "Projet"])).toEqual([
        "Projet",
        "PROJET/GÉNÉRAL",
        "Projet / achats",
        "projet/Budget",
      ]);
      expect(sorted(["Projet / Achats", "Projet /general"])).toEqual(["Projet /general", "Projet / Achats"]);
    });

    it("« Généralités » n'est pas « Général »", () => {
      expect(sorted(["Projet / Généralités", "Projet / Achats"])).toEqual(["Projet / Achats", "Projet / Généralités"]);
    });
  });

  it("titres et équipe affichée", () => {
    expect(channelTitle(inProjets)).toBe("#suivi");
    expect(channelTitle(dm)).toBe("Bob");
    const s = state({ teams: [projets] });
    expect(teamLabel(s, dm)).toBe("Message direct");
    expect(teamLabel(s, channel({ kind: "group" }))).toBe("Groupe");
    expect(teamLabel(s, inProjets)).toBe("Projets");
    expect(teamLabel(s, orphan)).toBe("Hors équipe");
  });
});

describe("fils et « Mes fils »", () => {
  const room = "!a:exemple.org";
  // $r1 : fil d'un autre, où l'on a participé (liste du serveur) ;
  // $r2 : fil lancé par soi ; $r3 : fil où l'on a répondu, avec des réponses
  // non lues ; $r5 : fil d'un autre, sans participation.
  const base = state({
    teamId: OTHER_TEAM,
    channels: [channel({ id: room, unreadThreads: ["$r3"] })],
    timelines: {
      [room]: timeline([
        message({ eventId: "$r1", ts: 100, thread: thread(2, 5_000) }),
        message({ eventId: "$r2", ts: 200, own: true, thread: thread(1, 3_000) }),
        message({ eventId: "$r3", ts: 300, thread: thread(4, 4_000) }),
        message({ eventId: "$m4", ts: 400 }),
        message({ eventId: "$r5", ts: 500, thread: thread(1, 7_000) }),
      ]),
      [`${room}|$r3`]: timeline([message({ eventId: "$x", own: true, ts: 4_000 })]),
    },
    participated: [
      { roomId: room, root: message({ eventId: "$r1", ts: 100, thread: thread(5, 6_000) }), unread: false },
      { roomId: "!pas-membre:exemple.org", root: message({ eventId: "$r9", thread: thread(1, 9_000) }), unread: true },
    ],
    threadsRead: {},
  });
  const ids = (s: State, filter: "mine" | "all") => knownThreads(s, filter).map((t) => t.root.eventId);

  it("« Mes fils » : lancés, répondus ou suivis par le serveur ; non lus d'abord, puis du plus récent", () => {
    expect(ids(base, "mine")).toEqual(["$r3", "$r1", "$r2"]);
  });

  it("« Tous » : aussi les fils des autres ; jamais un salon dont on n'est pas membre", () => {
    expect(ids(base, "all")).toEqual(["$r3", "$r5", "$r1", "$r2"]);
  });

  it("le résumé le plus récent l'emporte, avec le plus grand nombre de réponses", () => {
    const r1 = knownThreads(base, "mine").find((t) => t.root.eventId === "$r1");
    expect(r1?.root.thread).toMatchObject({ count: 5, latestTs: 6_000 });
  });

  it("non lu selon le serveur, sauf si le fil a été lu ici depuis la dernière réponse", () => {
    const unread = state({ ...base, participated: [{ ...base.participated[0], unread: true }] });
    expect(knownThreads(unread, "mine").find((t) => t.root.eventId === "$r1")?.fresh).toBe(true);
    const readHere = state({ ...unread, threadsRead: { $r1: 6_000 } });
    expect(knownThreads(readHere, "mine").find((t) => t.root.eventId === "$r1")?.fresh).toBe(false);
  });

  it("le compteur de « Fils de discussion » compte « Mes fils », quel que soit le filtre affiché (#515)", () => {
    // $r5, fil d'un autre sans participation, a aussi des réponses non lues : on ne le connaît
    // que par les canaux déjà ouverts, il ne doit pas faire monter le compteur à chaque visite.
    const others = state({ ...base, channels: [channel({ id: room, unreadThreads: ["$r3", "$r5"] })] });
    expect(knownThreads(others, "all").filter((t) => t.fresh).map((t) => t.root.eventId)).toEqual(["$r5", "$r3"]);
    expect(unreadThreadCount(state({ ...others, threadsFilter: "mine" }))).toBe(1);
    expect(unreadThreadCount(state({ ...others, threadsFilter: "all" }))).toBe(1);
  });
});

describe("fils de l’équipe ouverte (#1643)", () => {
  const [projets, reseau] = [team("!projets:exemple.org", "Projets"), team("!reseau:exemple.org", "Réseau")];
  const [suivi, cables, seul, bob] = ["!suivi:exemple.org", "!cables:exemple.org", "!seul:exemple.org", "!bob:exemple.org"];
  // Un fil lancé par soi, avec des réponses non lues, dans chaque canal ; et, dans deux équipes,
  // un fil d'un autre, sans participation.
  const rooms = [
    channel({ id: suivi, teamIds: [projets.id], unreadThreads: ["$suivi", "$suivi-autre"] }),
    channel({ id: cables, teamIds: [reseau.id], unreadThreads: ["$cables", "$cables-autre"] }),
    channel({ id: bob, kind: "dm", peer: "@bob:exemple.org", unreadThreads: ["$bob"] }),
  ];
  const mine = (eventId: string, ts: number) => message({ eventId, ts, own: true, thread: thread(1, ts) });
  const other = (eventId: string, ts: number) => message({ eventId, ts, thread: thread(1, ts) });
  const two = state({
    teams: [projets, reseau],
    teamId: projets.id,
    channels: rooms,
    replaced: [],
    timelines: {
      [suivi]: timeline([mine("$suivi", 100), other("$suivi-autre", 90)]),
      [cables]: timeline([mine("$cables", 200), other("$cables-autre", 190)]),
      [bob]: timeline([mine("$bob", 300)]),
    },
    participated: [],
    seenThreads: {},
    threadsRead: {},
  });
  const ids = (s: State, filter: "mine" | "all") => knownThreads(s, filter).map((t) => t.root.eventId);
  const there = (s: State) => [...teamsWithUnreadThreads(s)].sort();

  it("« Mes fils » et « Tous les fils » : l’équipe ouverte et les conversations privées, rien d’une autre équipe", () => {
    expect(ids(two, "mine")).toEqual(["$bob", "$suivi"]);
    expect(ids(two, "all")).toEqual(["$bob", "$suivi", "$suivi-autre"]);
    const next = state({ ...two, teamId: reseau.id });
    expect(ids(next, "mine")).toEqual(["$bob", "$cables"]);
    expect(ids(next, "all")).toEqual(["$bob", "$cables", "$cables-autre"]);
  });

  it("la liste du serveur suit la même règle", () => {
    const root = { ...mine("$serveur", 400), own: false };
    const s = state({ ...two, participated: [{ roomId: cables, root, unread: true }] });
    expect(ids(s, "mine")).not.toContain("$serveur");
    expect(ids(state({ ...s, teamId: reseau.id }), "mine")).toContain("$serveur");
  });

  it("la pastille compte ce que « Mes fils » montre ; le point va aux autres équipes seulement", () => {
    expect(unreadThreadCount(two)).toBe(2);
    expect(there(two)).toEqual([reseau.id]);
    expect(there(state({ ...two, teamId: reseau.id }))).toEqual([projets.id]);
  });

  it("n’allume aucun point : un fil lu, un fil où l’on n’a pas participé, un canal en sourdine, un canal des deux équipes", () => {
    const cable = (over: Partial<Channel>) => state({ ...two, channels: [rooms[0], channel({ ...rooms[1], ...over }), rooms[2]] });
    expect(there(cable({ unreadThreads: [] }))).toEqual([]);
    expect(there(cable({ unreadThreads: ["$cables-autre"] }))).toEqual([]);
    expect(there(cable({ notify: "mute" }))).toEqual([]);
    expect(there(cable({ teamIds: [projets.id, reseau.id] }))).toEqual([]);
  });

  it("les canaux sans équipe ont leur place, « Autres canaux », et son point", () => {
    const s = state({
      ...two,
      channels: [...rooms, channel({ id: seul, unreadThreads: ["$seul"] })],
      timelines: { ...two.timelines, [seul]: timeline([mine("$seul", 50)]) },
    });
    expect(ids(s, "mine")).not.toContain("$seul");
    expect(there(s)).toEqual([reseau.id, OTHER_TEAM].sort());
    expect(ids(state({ ...s, teamId: OTHER_TEAM }), "mine")).toEqual(["$bob", "$seul"]);
  });

  it("les fils d’un canal remplacé suivent sa nouvelle version, même s’il n’était dans aucune équipe (#1139)", () => {
    const s = state({
      ...two,
      replaced: [channel({ id: seul, replacedBy: suivi })],
      timelines: { ...two.timelines, [seul]: timeline([mine("$ancien", 50)]) },
    });
    expect(ids(s, "mine")).toEqual(["$bob", "$suivi", "$ancien"]);
    expect(ids(state({ ...s, teamId: reseau.id }), "mine")).not.toContain("$ancien");
  });

  it("l’écran dit l’équipe dès qu’il y en a deux ; avec une seule, tous les fils y sont et rien n’est à dire", () => {
    expect(threadsTeam(two)?.name).toBe("Projets");
    const one = state({ ...two, teams: [projets], channels: [rooms[0], rooms[2]] });
    expect(threadsTeam(one)).toBeNull();
    expect(there(one)).toEqual([]);
    // Sans aucune équipe, « Mes canaux » est seule : même règle.
    const none = state({ ...two, teams: [], teamId: OTHER_TEAM, channels: [channel({ ...rooms[0], teamIds: [] })] });
    expect(threadsTeam(none)).toBeNull();
    expect(ids(none, "mine")).toEqual(["$suivi"]);
  });
});

describe("messages chargés", () => {
  it("une seule fois chacun ; les réponses gardent leur fil, la racine non", () => {
    const room = "!a:exemple.org";
    const root = message({ eventId: "$r", thread: thread(1, 2_000) });
    const s = state({
      timelines: {
        [room]: timeline([root, message({ eventId: "$m" })]),
        [`${room}|$r`]: timeline([root, message({ eventId: "$reponse" })]),
      },
    });
    expect(loadedMessages(s).map(({ threadRoot, m }) => [m.eventId, threadRoot])).toEqual([
      ["$r", null],
      ["$m", null],
      ["$reponse", "$r"],
    ]);
  });
});

describe("sections", () => {
  it("sans ordre enregistré : Canaux, puis Messages directs", () => {
    expect(sectionOrderOf(state({ sectionOrder: [] }))).toEqual(DEFAULT_SECTION_ORDER);
    expect(sectionOrderOf(state({ sectionOrder: ["dms", "s1", "channels"] }))).toEqual(["dms", "s1", "channels"]);
  });

  it("une section reste visible dans l'espace où elle a été créée, sinon hors espace", () => {
    const teams = [team("!projets:exemple.org", "Projets")];
    expect(sectionHome({ id: "s1", name: "Suivi", spaceId: "!projets:exemple.org" }, teams)).toBe("!projets:exemple.org");
    expect(sectionHome({ id: "s2", name: "Ancienne", spaceId: "!disparu:exemple.org" }, teams)).toBe(OTHER_TEAM);
    expect(sectionHome({ id: "s3", name: "Libre", spaceId: null }, teams)).toBe(OTHER_TEAM);
  });
});

describe("niveaux de notification d’un canal (#500)", () => {
  const canal = channel({ name: "général" });
  const direct = channel({ name: "Marie Lefèvre", kind: "dm" });
  const groupe = channel({ name: "Sophie Martin, Luc Petit", kind: "group" });

  it("quatre niveaux, dans l’ordre des menus ; la sourdine est le quatrième", () => {
    for (const c of [canal, direct, groupe]) {
      expect(notifyLevels(c).map((x) => x.mode)).toEqual([null, "all", "mentions", "mute"]);
    }
    expect(notifyLevels(canal).map((x) => x.title)).toEqual([
      "Par défaut",
      "Tous les messages",
      "Mentions et mots-clés",
      "Aucune : mettre en sourdine",
    ]);
    expect(notifyLevels(canal).map((x) => x.shortTitle)).toEqual([
      "Par défaut",
      "Tous les messages",
      "Mentions et mots-clés",
      "Aucune (sourdine)",
    ]);
  });

  it("« Par défaut » dit ce qu’il vaut : les mentions dans un canal, tous les messages dans une conversation privée", () => {
    expect(notifyLevels(canal)[0]).toMatchObject({
      desc: "Dans un canal : les mentions et vos mots-clés.",
      shortDesc: "Mentions et mots-clés",
    });
    for (const c of [direct, groupe]) {
      expect(notifyLevels(c)[0]).toMatchObject({
        desc: "Dans un message direct : tous les messages.",
        shortDesc: "Tous les messages",
      });
    }
  });

  it("la sourdine parle de canal ou de conversation, et de la pastille rouge des mentions dans un canal seulement", () => {
    expect(notifyLevels(canal)[3].desc).toBe(
      "Ni notification ni non-lu : le canal passe en retrait dans la liste. Une mention de votre nom garde sa pastille rouge.",
    );
    expect(notifyLevels(direct)[3].desc).toBe("Ni notification ni non-lu : la conversation passe en retrait dans la liste.");
    expect(notifyLevels(direct)[3].shortDesc).toBe("Ni notification ni non-lu");
  });

  it("titre, portée et annonce", () => {
    expect(notifyTitle(canal)).toBe("Notifications de #général");
    expect(notifyTitle(direct)).toBe("Notifications de Marie Lefèvre");
    expect(notifyScope(canal)).toBe("Pour ce canal, sur tous vos appareils et dans Tchap web");
    expect(notifyScope(groupe)).toBe("Pour cette conversation, sur tous vos appareils et dans Tchap web");
    expect(notifySaved(canal, null)).toBe("Notifications de #général : par défaut");
    expect(notifySaved(canal, "all")).toBe("Notifications de #général : tous les messages");
    expect(notifySaved(direct, "mute")).toBe("Notifications de Marie Lefèvre : aucune, en sourdine");
  });
});

describe("mode démo", () => {
  // La démo répond par des minuteries (`window.setTimeout`) et le store
  // regarde le focus de la page : minuteries simulées, `window` et `document`
  // remplacés, et tout ce qui reste en attente annulé à la fin.
  beforeEach(() => {
    vi.useFakeTimers();
    vi.stubGlobal("window", globalThis);
    vi.stubGlobal("document", { hasFocus: () => true });
  });

  afterEach(() => {
    vi.clearAllTimers();
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  /** Laisse passer les délais de la démo, puis rend le résultat. */
  async function settle<T>(promise: Promise<T>): Promise<T> {
    await vi.advanceTimersByTimeAsync(2_000);
    return promise;
  }

  it("ouvre une session fictive, un canal et ses fils ; enregistre un message puis le retire", async () => {
    await settle(enterDemo());
    const s = getState();
    expect(s.mode).toBe("demo");
    expect(s.session.kind).toBe("ready");
    expect(s.teams.length).toBeGreaterThan(0);
    expect(s.channels.length).toBeGreaterThan(0);

    await settle(openChannel("migration", true));
    const opened = getState();
    expect(opened.channelId).toBe("migration");
    const items = opened.timelines.migration?.items ?? [];
    expect(items.length).toBeGreaterThan(0);
    expect(knownThreads(opened, "all").length).toBeGreaterThan(0);

    const first = items[0];
    toggleSaved("migration", null, first);
    expect(getState().saved.map((x) => x.key)).toContain(savedKey(first));
    toggleSaved("migration", null, first);
    expect(getState().saved.map((x) => x.key)).not.toContain(savedKey(first));
  });

  it("coupe un canal : ni non-lu ni mention, aussitôt puis à la mise à jour ; le réglage par défaut les rend", async () => {
    await settle(enterDemo());
    const incidents = () => getState().channels.find((c) => c.id === "incidents");
    expect(incidents()).toMatchObject({ notify: null, unread: true, mentions: 1 });

    const muting = setNotifyMode("incidents", "mute");
    // Avant même la réponse du moteur.
    expect(incidents()).toMatchObject({ notify: "mute", unread: false, mentions: 0 });
    await settle(muting);
    expect(incidents()).toMatchObject({ notify: "mute", unread: false, mentions: 0 });

    await settle(setNotifyMode("incidents", "all"));
    expect(incidents()).toMatchObject({ notify: "all", unread: true, mentions: 1 });
    await settle(setNotifyMode("incidents", null));
    expect(incidents()).toMatchObject({ notify: null, unread: true, mentions: 1 });
  });

  it("masque une conversation privée ouverte, en ouvre une autre, et la remet quand on la rouvre (#1825)", async () => {
    await settle(enterDemo());
    await settle(openChannel("dm-nh", true));
    const nadia = () => getState().channels.find((c) => c.id === "dm-nh");
    const hiding = setConversationHidden("dm-nh", true);
    // Avant même la réponse du moteur.
    expect(nadia()?.hidden).toBe(true);
    expect(getState().channelId).not.toBe("dm-nh");
    await settle(hiding);
    expect(nadia()?.hidden).toBe(true);
    await settle(openChannel("dm-nh", true));
    expect(nadia()?.hidden).toBe(false);
  });

  it("fenêtre et feuille « Notifications de … » (#500) : le réglage rend son refus, ou rien ; l’annonce se dit sans s’afficher", async () => {
    await settle(enterDemo());
    // Réussi : rien à montrer, et pas de message bref.
    expect(await settle(setNotifyMode("incidents", "mentions", true))).toBeNull();
    expect(getState().toast).toBeNull();
    const incidents = getState().channels.find((c) => c.id === "incidents");
    if (!incidents) throw new Error("canal de démo introuvable");
    expect(incidents.notify).toBe("mentions");

    announce(notifySaved(incidents, "mentions"));
    expect(getState().spoken).toBe("Notifications de #incidents-prod : mentions et mots-clés");
    expect(getState().toast).toBeNull();
    // La même phrase une seconde fois : la région est vidée, puis réécrite, pour être relue.
    announce(notifySaved(incidents, "mentions"));
    expect(getState().spoken).toBeNull();
    vi.advanceTimersByTime(100);
    expect(getState().spoken).toBe("Notifications de #incidents-prod : mentions et mots-clés");
    vi.advanceTimersByTime(6000);
    expect(getState().spoken).toBeNull();
  });

  it("ignorer @room (#500) : montré aussitôt, gardé d’un niveau à l’autre, perdu en sourdine où il est refusé", async () => {
    await settle(enterDemo());
    const incidents = () => getState().channels.find((c) => c.id === "incidents");
    expect(incidents()?.ignoreRoomMention ?? false).toBe(false);

    const ignoring = setRoomMentionIgnored("incidents", true);
    // Sans attendre la réponse.
    expect(incidents()).toMatchObject({ ignoreRoomMention: true, notify: null });
    expect(await settle(ignoring)).toBeNull();
    expect(getState().toast).toBeNull();
    await settle(setNotifyMode("incidents", "all", true));
    expect(incidents()).toMatchObject({ ignoreRoomMention: true, notify: "all" });

    const muting = setNotifyMode("incidents", "mute", true);
    expect(incidents()).toMatchObject({ ignoreRoomMention: false, notify: "mute" });
    await settle(muting);
    // En sourdine, le moteur refuse : le refus revient à l’appelant, sans message bref.
    expect(await settle(setRoomMentionIgnored("incidents", true))).toBe(
      "Réglage de @room impossible : ce canal est en sourdine",
    );
    expect(getState().toast).toBeNull();
    expect(incidents()).toMatchObject({ ignoreRoomMention: false, notify: "mute" });
    await settle(setNotifyMode("incidents", null, true));
    expect(incidents()).toMatchObject({ ignoreRoomMention: false, notify: null });

    const c = incidents();
    if (!c) throw new Error("canal de démo introuvable");
    expect(roomMentionSaved(c, true)).toBe("Notifications de #incidents-prod : mentions de tout le canal ignorées");
    expect(roomMentionSaved(c, false)).toBe("Notifications de #incidents-prod : mentions de tout le canal rétablies");
    expect(ROOM_MENTION.muted).toBe("Sans objet : le canal est en sourdine.");
  });

  it("supprime un message seulement après la confirmation", async () => {
    await settle(enterDemo());
    await settle(openChannel("migration", true));
    const target = getState().timelines.migration?.items.find((m) => m.eventId && m.kind === "text");
    if (!target?.eventId) throw new Error("aucun message à supprimer dans le canal de démo");
    const kind = () => getState().timelines.migration?.items.find((m) => m.eventId === target.eventId)?.kind;

    // La demande ouvre la fenêtre de confirmation, sans rien supprimer.
    askDelete("migration", null, target);
    expect(getState().modal).toBe("delete-message");
    expect(getState().deleting?.eventId).toBe(target.eventId);
    await vi.advanceTimersByTimeAsync(2_000);
    expect(kind()).toBe("text");

    // « Annuler » : la fenêtre se ferme, le message reste.
    closeModal();
    await vi.advanceTimersByTimeAsync(2_000);
    expect(getState().modal).toBeNull();
    expect(kind()).toBe("text");

    // « Supprimer » : le message choisi est supprimé, et la fenêtre se ferme.
    askDelete("migration", null, target);
    expect(await settle(confirmDelete())).toBeNull();
    expect(getState().modal).toBeNull();
    expect(getState().deleting).toBeNull();
    expect(kind()).toBe("redacted");
  });
});
