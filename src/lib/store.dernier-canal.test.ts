// Au lancement, l'app rouvre l'équipe et le canal qui étaient ouverts (#1483), sans rien marquer
// comme lu que la personne n'ait vu. Un lancement, ici, c'est le store rechargé ; le stockage de
// l'appareil et le moteur simulé, eux, restent.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Backend, BackendEvents, Channel, SessionState, Team } from "./types";

const GENERAL = "!general:exemple.org";
const PROJET = "!projet:exemple.org";
const AUTRE = "!autre:exemple.org";
const DIRECT = "!direct:exemple.org";
const KEY = "alpaga.dernierCanal";

const READY: SessionState = {
  kind: "ready",
  userId: "@moi:exemple.org",
  displayName: "Moi",
  avatar: null,
  verified: true,
} as SessionState;

const engine = vi.hoisted(() => ({
  events: null as unknown,
  session: null as unknown,
  channels: [] as unknown[],
  replaced: [] as unknown[],
  read: [] as string[],
}));
const stored = new Map<string, string>();
let focused = true;

vi.mock("./links", async (original) => ({ ...(await original<typeof import("./links")>()), isTauri: () => true }));
vi.mock("./tauri", () => ({
  createTauriBackend: (): Backend =>
    new Proxy(
      {
        mode: "tauri",
        on: async (next: BackendEvents) => {
          engine.events = next;
          return () => {};
        },
        sessionState: async () => engine.session,
        roomsSnapshot: async () => rooms(),
        threadsParticipated: async () => ({ items: [], loading: false }),
        savedMessages: async () => [],
        recentMentions: async () => [],
        reminders: async () => [],
        markRead: async (roomId: string) => void engine.read.push(roomId),
      } as Record<string, unknown>,
      { get: (target, name: string) => (name in target ? target[name] : async () => undefined) },
    ) as unknown as Backend,
  startupProbe: async () => false,
  startupProbeDone: async () => {},
}));

const team = (id: string, name: string): Team => ({ id, name, avatar: null }) as Team;
const channel = (id: string, name: string, over: Partial<Channel> = {}): Channel => ({
  id,
  teamIds: ["!a:exemple.org"],
  name,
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
const everything = () => [
  channel(GENERAL, "a-general"),
  channel(PROJET, "projet", { teamIds: ["!b:exemple.org"] }),
  channel(AUTRE, "b-autre"),
];
const rooms = () => ({
  teams: [team("!a:exemple.org", "A"), team("!b:exemple.org", "B")],
  channels: engine.channels as Channel[],
  replaced: engine.replaced as never[],
  sections: [],
  sectionOrder: [],
});
const events = () => engine.events as BackendEvents;

/** Ferme l'app et la relance : un store neuf. */
async function launch(before?: (store: typeof import("./store")) => void) {
  vi.clearAllTimers();
  vi.resetModules();
  const store = await import("./store");
  before?.(store);
  await store.boot();
  await vi.advanceTimersByTimeAsync(0);
  return store;
}

describe("dernier canal ouvert, au lancement (#1483)", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    stored.clear();
    stored.set("alpaga.welcomeSeen", "true");
    focused = true;
    engine.session = READY;
    engine.channels = everything();
    engine.replaced = [];
    engine.read.length = 0;
    vi.stubGlobal("window", globalThis);
    // Le store y écoute la perte et le retour du réseau (#1544) ; `globalThis`, sous Node, n'en a pas.
    vi.stubGlobal("addEventListener", () => {});
    vi.stubGlobal("document", { hasFocus: () => focused, addEventListener: () => {}, querySelector: () => null });
    vi.stubGlobal("localStorage", {
      getItem: (key: string) => stored.get(key) ?? null,
      setItem: (key: string, value: string) => void stored.set(key, value),
      removeItem: (key: string) => void stored.delete(key),
    });
  });

  afterEach(() => {
    vi.clearAllTimers();
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  it("rouvre l'équipe et le canal qui étaient ouverts", async () => {
    const first = await launch();
    expect(first.getState().channelId).toBe(GENERAL);
    await first.openChannel(PROJET, true);
    const next = await launch();
    expect(next.getState()).toMatchObject({ channelId: PROJET, teamId: "!b:exemple.org" });
    // Et encore au lancement d'après, sans y avoir touché.
    await vi.advanceTimersByTimeAsync(next.PLACE_DELAY);
    expect((await launch()).getState().channelId).toBe(PROJET);
  });

  it("changer d'équipe compte comme ouvrir un canal", async () => {
    (await launch()).selectTeam("!b:exemple.org");
    expect((await launch()).getState().channelId).toBe(PROJET);
  });

  it("fenêtre cachée ou sans le focus : le canal rouvert garde ses non-lus, jusqu'au retour dessus", async () => {
    await (await launch()).openChannel(PROJET, true);
    engine.channels = everything().map((c) => (c.id === PROJET ? { ...c, unread: true, mentions: 1 } : c));
    engine.read.length = 0;
    focused = false;
    const store = await launch();
    expect(store.getState().channelId).toBe(PROJET);
    events().timeline({ roomId: PROJET, threadRoot: null, items: [], atStart: true } as never);
    await vi.advanceTimersByTimeAsync(10_000);
    expect(engine.read).toEqual([]);
    focused = true;
    store.markCurrentRead();
    await vi.advanceTimersByTimeAsync(2_000);
    expect(engine.read).toEqual([PROJET]);
  });

  it("pendant l'écran de chargement, rien n'est lu ; la conversation affichée, si", async () => {
    await (await launch()).openChannel(PROJET, true);
    engine.channels = everything().map((c) => (c.id === PROJET ? { ...c, unread: true } : c));
    engine.session = { kind: "syncing", userId: "@moi:exemple.org" };
    engine.read.length = 0;
    await launch();
    await vi.advanceTimersByTimeAsync(2_000);
    expect(engine.read).toEqual([]);
    events().session(READY);
    await vi.advanceTimersByTimeAsync(2_000);
    expect(engine.read).toEqual([PROJET]);
  });

  it("canal quitté depuis : comme avant, le premier canal de la première équipe", async () => {
    await (await launch()).openChannel(PROJET, true);
    engine.channels = everything().filter((c) => c.id !== PROJET);
    expect((await launch()).getState()).toMatchObject({ channelId: GENERAL, teamId: "!a:exemple.org" });
  });

  it("canal remplacé depuis : sa nouvelle version", async () => {
    await (await launch()).openChannel(PROJET, true);
    engine.channels = [...everything().filter((c) => c.id !== PROJET), channel("!v2:exemple.org", "projet", { teamIds: ["!b:exemple.org"] })];
    engine.replaced = [{ ...channel(PROJET, "projet"), replacedBy: "!v2:exemple.org" }];
    expect((await launch()).getState().channelId).toBe("!v2:exemple.org");
  });

  it("une conversation directe se rouvre dans l'équipe où l'on était", async () => {
    engine.channels = [...everything(), channel(DIRECT, "Camille", { teamIds: [], kind: "dm" })];
    const store = await launch();
    store.selectTeam("!b:exemple.org");
    await store.openChannel(DIRECT, true);
    expect((await launch()).getState()).toMatchObject({ channelId: DIRECT, teamId: "!b:exemple.org" });
    // L'équipe quittée depuis : la conversation se rouvre dans la première.
    stored.set(KEY, JSON.stringify({ teamId: "!quittee:exemple.org", channelId: DIRECT }));
    expect((await launch()).getState()).toMatchObject({ channelId: DIRECT, teamId: "!a:exemple.org" });
  });

  it("une notification cliquée passe avant", async () => {
    await (await launch()).openChannel(PROJET, true);
    // La notification arrive avant la liste des canaux.
    const list = engine.channels;
    engine.channels = [];
    const store = await launch();
    events().openRoom(AUTRE, null);
    engine.channels = list;
    events().rooms(rooms());
    await vi.advanceTimersByTimeAsync(0);
    expect(store.getState().channelId).toBe(AUTRE);
    events().rooms(rooms());
    await vi.advanceTimersByTimeAsync(10_000);
    expect(store.getState().channelId).toBe(AUTRE);
  });

  it("l'app fermée juste après l'ouverture ne recommence pas avec le même canal", async () => {
    await (await launch()).openChannel(PROJET, true);
    expect((await launch()).getState().channelId).toBe(PROJET);
    expect((await launch()).getState().channelId).toBe(GENERAL);
  });

  it("s'efface à la déconnexion, et reste si la session n'a pas pu être lue", async () => {
    const store = await launch();
    await store.openChannel(PROJET, true);
    store.onSession({ kind: "loggedOut", error: "Impossible de lire le trousseau : accès refusé", kept: true });
    expect(stored.has(KEY)).toBe(true);
    store.onSession({ kind: "loggedOut", error: null, kept: false });
    expect(stored.has(KEY)).toBe(false);
  });

  it("déconnecté juste après le lancement : rien ne se garde ensuite", async () => {
    await (await launch()).openChannel(PROJET, true);
    const store = await launch();
    store.onSession({ kind: "loggedOut", error: null, kept: false });
    await vi.advanceTimersByTimeAsync(store.PLACE_DELAY * 2);
    expect(stored.has(KEY)).toBe(false);
  });

  it("ni la démo ni le téléphone ne gardent ou ne rouvrent un canal", async () => {
    const phone = await launch((store) => store.setAutoOpen(false));
    await phone.openChannel(PROJET, true);
    expect(stored.has(KEY)).toBe(false);
    stored.set(KEY, JSON.stringify({ teamId: "!b:exemple.org", channelId: PROJET }));
    expect((await launch((store) => store.setAutoOpen(false))).getState().channelId).toBeNull();
  });

  it("une valeur illisible est ignorée", async () => {
    for (const value of ["{", "null", "3", '{"channelId":4}']) {
      stored.set(KEY, value);
      expect((await launch()).getState().channelId).toBe(GENERAL);
    }
  });

  // Même lancement, autre chose gardée : jusqu'où les réponses des fils ont été vues.
  it("la marque des réponses de fil (#1740) : rien pour les fils d'avant la première utilisation, et une réponse vue le reste", async () => {
    const debut = Date.now();
    const reponse = (ts: number) => {
      engine.channels = everything().map((c) =>
        c.id === AUTRE ? { ...c, unreadThreads: ["$fil"], unreadThreadTs: { $fil: ts } } : c,
      );
    };
    const marque = (store: typeof import("./store")) =>
      store.hasOtherReplies(store.getState(), store.getState().channels.find((c) => c.id === AUTRE)!);

    reponse(debut - 1_000);
    expect(marque(await launch())).toBe(false);
    // Une réponse arrivée pendant que l'app était fermée.
    reponse(debut + 30_000);
    let store = await launch();
    expect(marque(store)).toBe(true);
    await store.openChannel(AUTRE, true);
    expect(marque(store)).toBe(false);
    await store.openChannel(GENERAL, true);
    store = await launch();
    expect(marque(store)).toBe(false);

    // Déconnexion : rien n'en reste sur l'appareil.
    store.onSession({ kind: "loggedOut", error: null, kept: false } as SessionState);
    expect(stored.has("alpaga.reponsesVues")).toBe(false);
  });
});
