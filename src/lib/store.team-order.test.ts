// Ordre des équipes (#1816) : il change aussitôt à l’écran, puis dans le compte ; refusé, il
// revient. Ici, un faux moteur.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Backend, BackendEvents, Team } from "./types";

const A = "!a:exemple.org";
const B = "!b:exemple.org";
const C = "!c:exemple.org";

let events: BackendEvents | null = null;
let teams: Team[] = [];
const setTeamOrder = vi.fn(async (_ids: string[]) => {});
const update = () => ({ teams, channels: [], sections: [], sectionOrder: [] });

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
        roomsSnapshot: async () => update(),
        threadsParticipated: async () => ({ items: [], loading: false }),
        savedMessages: async () => [],
        setTeamOrder: (ids: string[]) => setTeamOrder(ids),
      } as Record<string, unknown>,
      { get: (target, name: string) => (name in target ? target[name] : async () => undefined) },
    ) as unknown as Backend,
}));

const { enterDemo, getState, moveTeam, placeTeam } = await import("./store");

const team = (id: string, name: string): Team => ({ id, name, avatar: null, memberCount: 2, canAddChannels: true });
const order = () => getState().teams.map((t) => t.id);

beforeEach(async () => {
  vi.useFakeTimers();
  vi.stubGlobal("window", globalThis);
  vi.stubGlobal("document", { hasFocus: () => true, querySelector: () => null });
  teams = [team(A, "Ateliers"), team(B, "Bureau"), team(C, "Cabinet")];
  setTeamOrder.mockReset();
  setTeamOrder.mockResolvedValue(undefined);
  const started = enterDemo();
  await vi.advanceTimersByTimeAsync(2_000);
  await started;
  expect(order()).toEqual([A, B, C]);
});

afterEach(async () => {
  // La phrase affichée et l’ordre en attente s’en vont avec leur délai.
  await vi.advanceTimersByTimeAsync(10_000);
  vi.clearAllTimers();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

describe("ordre des équipes", () => {
  it("change aussitôt, et une liste encore à l’ancien ordre ne le défait pas", async () => {
    let done = () => {};
    setTeamOrder.mockReturnValueOnce(new Promise<void>((resolve) => (done = resolve)));
    const moving = placeTeam(C, A);
    expect(order()).toEqual([C, A, B]);
    expect(getState().spoken).toBe("Cabinet, équipe 1 sur 3");
    expect(setTeamOrder).toHaveBeenCalledWith([C, A, B]);
    // La synchronisation apporte autre chose avant le nouvel ordre, et une équipe de plus.
    teams = [...teams, team("!d:exemple.org", "Direction")];
    events!.rooms(update() as never);
    expect(order()).toEqual([C, A, B, "!d:exemple.org"]);
    done();
    await moving;
  });

  it("monte et descend d’un cran, sans rien envoyer aux extrémités", () => {
    moveTeam(A, -1);
    moveTeam(C, 1);
    void placeTeam(B, C);
    expect(setTeamOrder).not.toHaveBeenCalled();
    moveTeam(A, 1);
    expect(order()).toEqual([B, A, C]);
    moveTeam(A, 1);
    expect(order()).toEqual([B, C, A]);
    moveTeam(A, -1);
    expect(order()).toEqual([B, A, C]);
  });

  it("revient à l’ordre du compte si le serveur refuse, et le dit", async () => {
    setTeamOrder.mockRejectedValueOnce("Tchap a refusé le changement");
    await placeTeam(C, A);
    expect(order()).toEqual([A, B, C]);
    expect(getState().toast).toBe("Déplacement impossible\u00a0: Tchap a refusé le changement");
  });
});
