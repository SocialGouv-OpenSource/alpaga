// Au bureau, le fil ouvert à droite reste quand on va ailleurs (#1841) : ce qui le ferme, et ce
// qu’il continue de recevoir quand son canal n’est plus celui affiché. Ici, un faux moteur.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Backend, BackendEvents, Channel, SessionState } from "./types";

const A = "!fil:exemple.org";
const B = "!ailleurs:exemple.org";
const ROOT = "$racine";
const FIL = { kind: "thread", roomId: A, rootId: ROOT };

let events: BackendEvents | null = null;
let channels: Channel[] = [];
const calls: string[] = [];
const etroite = vi.hoisted(() => ({ oui: false }));
vi.mock("./drawer", () => ({ isNarrow: () => etroite.oui }));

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
        directRoom: async () => null,
        timelineClose: async (roomId: string, root: string | null) => void calls.push(`ferme ${roomId} ${root}`),
        markRead: async (roomId: string, root: string | null = null) => void calls.push(`lu ${roomId} ${root}`),
        setActiveRoom: async (roomId: string | null, thread: unknown) =>
          void calls.push(`à l'écran ${roomId} ${JSON.stringify(thread)}`),
      } as Record<string, unknown>,
      { get: (target, name: string) => (name in target ? target[name] : async () => undefined) },
    ) as unknown as Backend,
}));

const {
  closeDirectDraft,
  closeRhs,
  enterDemo,
  getState,
  goToMessage,
  leaveChannel,
  markCurrentRead,
  messagePerson,
  onSession,
  openChannel,
  openThread,
  setChatCovered,
  toggleRhs,
} = await import("./store");

const channel = (id: string, over: Partial<Channel> = {}): Channel =>
  ({ id, name: id === A ? "projet" : "annonces", teamIds: [], kind: "team", unreadThreads: [], aliases: [], order: 0, section: null, ...over }) as Channel;

function list(next: Channel[]) {
  channels = next;
  events!.rooms({ teams: [], channels, sections: [], sectionOrder: [] });
}
const reponse = (roomId: string, root: string) =>
  events!.timeline({ roomId, threadRoot: root, items: [], atStart: true });
const fermetures = () => calls.filter((c) => c.startsWith("ferme") && !c.endsWith("null"));

beforeEach(async () => {
  vi.useFakeTimers();
  vi.stubGlobal("window", globalThis);
  vi.stubGlobal("document", { hasFocus: () => true, querySelector: () => null });
  vi.stubGlobal("CSS", { escape: (text: string) => text });
  etroite.oui = false;
  channels = [channel(A), channel(B)];
  const started = enterDemo();
  await vi.advanceTimersByTimeAsync(2_000);
  await started;
  await openThread(A, ROOT);
  await vi.advanceTimersByTimeAsync(2_000);
  calls.length = 0;
});

afterEach(async () => {
  await vi.advanceTimersByTimeAsync(10_000);
  vi.clearAllTimers();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

describe("le fil ouvert à droite reste (#1841)", () => {
  it("quand on ouvre un autre canal, ou une conversation pas encore commencée", async () => {
    await openChannel(B, true);
    expect(getState()).toMatchObject({ channelId: B, rhs: FIL });
    await messagePerson({ userId: "@bob:exemple.org", name: "Bob" } as Parameters<typeof messagePerson>[0]);
    expect(getState()).toMatchObject({ view: "direct", rhs: FIL });
    expect(fermetures()).toEqual([]);
    // Le moteur sait que le canal a changé, et que le fil est toujours sous les yeux.
    expect(calls).toContain(`à l'écran ${B} ${JSON.stringify({ roomId: A, rootId: ROOT })}`);
  });

  it("ses réponses se marquent comme lues, sans toucher à son canal ni à un autre fil", async () => {
    await openChannel(B, true);
    await vi.advanceTimersByTimeAsync(2_000);
    calls.length = 0;
    reponse(A, ROOT);
    reponse(A, "$autre");
    await vi.advanceTimersByTimeAsync(2_000);
    expect(calls.filter((c) => c.startsWith("lu"))).toEqual([`lu ${A} ${ROOT}`]);
  });

  it("la liste des canaux dit ses réponses non lues : lues aussi", async () => {
    await openChannel(B, true);
    await vi.advanceTimersByTimeAsync(2_000);
    calls.length = 0;
    list([channel(A, { unreadThreads: [ROOT] }), channel(B)]);
    await vi.advanceTimersByTimeAsync(2_000);
    expect(calls.filter((c) => c.startsWith("lu"))).toEqual([`lu ${A} ${ROOT}`]);
  });

  it("fenêtre sans le focus : rien n'est lu", async () => {
    await openChannel(B, true);
    await vi.advanceTimersByTimeAsync(2_000);
    calls.length = 0;
    vi.stubGlobal("document", { hasFocus: () => false, querySelector: () => null });
    reponse(A, ROOT);
    await vi.advanceTimersByTimeAsync(2_000);
    expect(calls.filter((c) => c.startsWith("lu"))).toEqual([]);
  });

  it("chat recouvert par un onglet : rien n'est lu, et tout l'est au retour", async () => {
    await openChannel(B, true);
    await vi.advanceTimersByTimeAsync(2_000);
    calls.length = 0;
    setChatCovered(true);
    reponse(A, ROOT);
    list([channel(A, { unreadThreads: [ROOT] }), channel(B)]);
    await vi.advanceTimersByTimeAsync(2_000);
    expect(calls.filter((c) => c.startsWith("lu"))).toEqual([]);
    setChatCovered(false);
    markCurrentRead();
    await vi.advanceTimersByTimeAsync(2_000);
    expect(calls.filter((c) => c.startsWith("lu"))).toEqual([`lu ${A} ${ROOT}`]);
  });

  it("ses droits sont relus quand ils changent", async () => {
    await openChannel(B, true);
    const version = getState().membersVersion;
    events!.rightsChanged(A);
    expect(getState().membersVersion).toBe(version + 1);
  });

  it("aller à un de ses messages laisse le canal affiché en place", async () => {
    await openChannel(B, true);
    await goToMessage(A, "$reponse", ROOT);
    expect(getState()).toMatchObject({ channelId: B, rhs: FIL });
  });

  it("ouvrir un autre fil le remplace, et le ferme une seule fois dans le moteur", async () => {
    await openThread(B, "$deux");
    expect(getState()).toMatchObject({ channelId: B, rhs: { kind: "thread", roomId: B, rootId: "$deux" } });
    expect(fermetures()).toEqual([`ferme ${A} ${ROOT}`]);
  });

  it("un autre fil demandé, puis un autre canal choisi aussitôt : le premier fil reste, et vit toujours", async () => {
    const demande = openThread(B, "$deux");
    await openChannel(A, true);
    await demande;
    expect(getState()).toMatchObject({ channelId: A, rhs: FIL });
    expect(fermetures()).toEqual([]);
  });
});

describe("le fil ouvert à droite se ferme", () => {
  it("quand son canal est quitté d'ici, sans changer le canal affiché", async () => {
    await openChannel(B, true);
    await leaveChannel(A);
    list([channel(B)]);
    expect(getState()).toMatchObject({ channelId: B, rhs: null, toast: null });
    expect(fermetures()).toEqual([`ferme ${A} ${ROOT}`]);
  });

  it("quand son canal disparaît sans nous, et le dit", async () => {
    await openChannel(B, true);
    list([channel(B)]);
    expect(getState()).toMatchObject({ channelId: B, rhs: null, toast: "Vous n’êtes plus membre de #projet." });
  });

  it("mais ni quand la liste se recharge, ni quand on quitte le canal affiché", async () => {
    await openChannel(B, true);
    list([]);
    expect(getState().rhs).toEqual(FIL);
    list([channel(A), channel(B)]);
    await leaveChannel(B);
    expect(getState()).toMatchObject({ channelId: A, rhs: FIL });
  });

  it("à la déconnexion ; ⌘. ne le rouvre pas dans le compte suivant", async () => {
    await openChannel(B, true);
    closeRhs();
    onSession({ kind: "loggedOut" } as SessionState);
    channels = [channel(A), channel(B)];
    const suivant = enterDemo();
    await vi.advanceTimersByTimeAsync(2_000);
    await suivant;
    toggleRhs();
    expect(getState().rhs).toBeNull();
  });

  it("dans une fenêtre très étroite, où il cacherait le canal choisi", async () => {
    etroite.oui = true;
    await openChannel(B, true);
    expect(getState()).toMatchObject({ channelId: B, rhs: null });
    expect(fermetures()).toEqual([`ferme ${A} ${ROOT}`]);
  });
});

describe("conversation à commencer, au téléphone (#2025)", () => {
  it("la quitter ramène au canal du dessous, qui devient lu ; tant qu’elle le couvre, il ne l’est pas", async () => {
    await openChannel(B, true);
    await messagePerson({ userId: "@bob:exemple.org", name: "Bob" } as Parameters<typeof messagePerson>[0]);
    await vi.advanceTimersByTimeAsync(2_000);
    calls.length = 0;
    list([channel(A), channel(B, { unread: true })]);
    await vi.advanceTimersByTimeAsync(2_000);
    expect(calls.filter((c) => c.startsWith("lu"))).toEqual([]);
    closeDirectDraft();
    await vi.advanceTimersByTimeAsync(2_000);
    expect(getState()).toMatchObject({ view: "channel", channelId: B, directDraft: null });
    expect(calls.filter((c) => c.startsWith("lu"))).toEqual([`lu ${B} null`]);
  });
});
