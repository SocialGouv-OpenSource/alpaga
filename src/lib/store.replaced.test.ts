// Canal remplacé par une nouvelle version (#1139) : le moteur le sort de la liste et le donne à
// part, dans `replaced`. L’ouvrir mène à la nouvelle version, sauf pour un message à lui. Ici, un
// faux moteur.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Backend, BackendEvents, Channel } from "./types";

const OLD = "!ancien:exemple.org";
const NEW = "!nouveau:exemple.org";
const OTHER = "!autre:exemple.org";

let events: BackendEvents | null = null;
let channels: Channel[] = [];
const join = vi.fn(async (_id: string, _via: string[]) => {});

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
        join: (id: string, via: string[]) => join(id, via),
      } as Record<string, unknown>,
      { get: (target, name: string) => (name in target ? target[name] : async () => undefined) },
    ) as unknown as Backend,
}));

const { channelById, enterDemo, getState, goToMessage, goToReplacement, openChannel, openPermalink } = await import("./store");
const { clearHistory, recordChannel, stepHistory } = await import("./history");

const channel = (id: string, name: string, over: Partial<Channel> = {}): Channel =>
  ({ id, name, teamIds: [], kind: "team", unreadThreads: [], aliases: [], order: 0, section: null, invited: false, ...over }) as Channel;
const old = channel(OLD, "projet", { replacedBy: NEW });

/** Le moteur envoie une nouvelle liste. */
function list(next: Channel[], replaced: Channel[] = []) {
  channels = next;
  events!.rooms({ teams: [], channels, replaced, sections: [], sectionOrder: [] });
}

/** La nouvelle version est rejointe : l’ancien canal passe à part. */
const upgraded = () => list([channel(OTHER, "annonces"), channel(NEW, "projet")], [old]);

describe("canal remplacé par une nouvelle version", () => {
  beforeEach(async () => {
    vi.useFakeTimers();
    vi.stubGlobal("window", globalThis);
    vi.stubGlobal("document", { hasFocus: () => true, querySelector: () => null });
    vi.stubGlobal("CSS", { escape: (text: string) => text });
    join.mockClear();
    clearHistory();
    channels = [old, channel(OTHER, "annonces")];
    const started = enterDemo();
    await vi.advanceTimersByTimeAsync(2_000);
    await started;
    await openChannel(OLD, true);
  });

  afterEach(async () => {
    // La phrase affichée s’en va avec son délai.
    await vi.advanceTimersByTimeAsync(10_000);
    vi.clearAllTimers();
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  it("reste ouvert tant que la suite n’est pas rejointe, puis y mène", async () => {
    expect(getState().channelId).toBe(OLD);
    await goToReplacement(old);
    expect(join).toHaveBeenCalledWith(NEW, []);
    upgraded();
    expect(getState().channelId).toBe(NEW);
  });

  it("rejointe d’un autre appareil : le canal ouvert passe à la suite, et le dit", () => {
    upgraded();
    expect(getState().channelId).toBe(NEW);
    expect(getState().toast).toBe("#projet a été remplacé par une nouvelle version : vous y êtes.");
  });

  it("un lien vers l’ancien canal ouvre le nouveau", async () => {
    upgraded();
    await openChannel(OTHER, true);
    openPermalink({ kind: "room", id: OLD }, "https://exemple.org");
    expect(getState().channelId).toBe(NEW);
  });

  it("aller à un message de l’ancien canal l’ouvre, lui, et il le reste", async () => {
    upgraded();
    void goToMessage(OLD, "$message");
    await vi.advanceTimersByTimeAsync(0);
    expect(getState().channelId).toBe(OLD);
    expect(channelById(getState(), OLD)?.name).toBe("projet");
    // La liste suivante ne fait pas quitter le message qu’on lit.
    upgraded();
    expect(getState().channelId).toBe(OLD);
  });

  it("la bannière d’un message de l’ancien canal l’ouvre, lui", async () => {
    upgraded();
    await openChannel(OTHER, true);
    events!.openRoom(OLD, null);
    expect(getState().channelId).toBe(OLD);
  });

  it("la bannière touchée avant l’arrivée de la liste l’ouvre aussi, lui", async () => {
    await openChannel(OTHER, true);
    list([channel(OTHER, "annonces")]);
    events!.openRoom(OLD, null);
    expect(getState().channelId).toBe(OTHER);
    upgraded();
    expect(getState().channelId).toBe(OLD);
  });

  it("la suite quittée, l’ancien canal reprend sa place", async () => {
    upgraded();
    list([old, channel(OTHER, "annonces")]);
    await openChannel(OLD, true);
    expect(getState().channelId).toBe(OLD);
  });

  it("Précédent mène à la nouvelle version, sans repasser par le canal ouvert", async () => {
    for (const id of [OLD, OTHER]) recordChannel(id);
    upgraded();
    await openChannel(OTHER, true);
    expect(stepHistory(-1)).toBe(true);
    expect(getState().channelId).toBe(NEW);
    expect(stepHistory(-1)).toBe(false);
  });
});
