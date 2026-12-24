// Un canal ouvert qui sort de la liste s’explique (#1095) : quitté depuis un autre appareil,
// ou retiré par un administrateur. Quitté d’ici, rien à dire. Ici, un faux moteur.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Backend, BackendEvents, Channel } from "./types";

const OPEN = "!ouvert:exemple.org";
const OTHER = "!autre:exemple.org";

let events: BackendEvents | null = null;
let channels: Channel[] = [];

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
        // La liste sans le canal arrive avant la réponse, comme avec le vrai moteur.
        leave: async (id: string) => list(channels.filter((c) => c.id !== id)),
      } as Record<string, unknown>,
      { get: (target, name: string) => (name in target ? target[name] : async () => undefined) },
    ) as unknown as Backend,
}));

const { declineInvite, enterDemo, getState, leaveChannel, openChannel } = await import("./store");

const channel = (id: string, name: string, over: Partial<Channel> = {}): Channel =>
  ({ id, name, teamIds: [], kind: "team", unreadThreads: [], aliases: [], order: 0, section: null, ...over }) as Channel;

/** Le moteur envoie une nouvelle liste. */
function list(next: Channel[]) {
  channels = next;
  events!.rooms({ teams: [], channels, sections: [], sectionOrder: [] });
}

describe("canal ouvert sorti de la liste", () => {
  beforeEach(async () => {
    vi.useFakeTimers();
    vi.stubGlobal("window", globalThis);
    vi.stubGlobal("document", { hasFocus: () => true });
    channels = [channel(OPEN, "ancien-projet"), channel(OTHER, "annonces")];
    const started = enterDemo();
    await vi.advanceTimersByTimeAsync(2_000);
    await started;
    await openChannel(OPEN, true);
  });

  afterEach(async () => {
    // La phrase affichée s’en va avec son délai.
    await vi.advanceTimersByTimeAsync(10_000);
    vi.clearAllTimers();
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  it("le dit, et passe à un autre canal", () => {
    list([channel(OTHER, "annonces")]);
    expect(getState().toast).toBe("Vous n’êtes plus membre de #ancien-projet.");
    expect(getState().channelId).toBe(OTHER);
  });

  it("parle d’une conversation pour un message direct", async () => {
    list([channel(OPEN, "Marie Lefèvre", { kind: "dm" }), channel(OTHER, "annonces")]);
    list([channel(OTHER, "annonces")]);
    expect(getState().toast).toBe("Vous n’êtes plus dans la conversation avec Marie Lefèvre.");
  });

  it("ne dit rien quand on le quitte d’ici, ni pour un autre canal", async () => {
    list([channel(OPEN, "ancien-projet")]);
    expect(getState().toast).toBeNull();
    list([channel(OPEN, "ancien-projet"), channel(OTHER, "annonces")]);
    expect(await leaveChannel(OPEN)).toBeNull();
    expect(getState().toast).toBeNull();
    expect(getState().channelId).toBe(OTHER);
  });

  it("refuser une invitation ne ferme pas le canal ouvert entre-temps (#1153)", async () => {
    list([channel(OPEN, "nouveau-projet", { invited: true }), channel(OTHER, "annonces")]);
    await declineInvite(OPEN);
    expect(getState().toast).toBeNull();
    expect(getState().channelId).toBe(OTHER);
  });
});
