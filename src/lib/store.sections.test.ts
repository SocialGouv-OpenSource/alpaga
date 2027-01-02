// Les sections de la liste des canaux (#1922) : chaque geste réussi est dit une fois aux lecteurs
// d’écran, avec le nom de la section ; un refus du serveur ne dit rien de plus. Ici, un faux moteur.

import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { Backend, Section } from "./types";

const PROJETS = "section.projets";
const projets = (): Section => ({ id: PROJETS, name: "Projets", spaceId: null });
const engine = { refuse: false };
const answer = async () => {
  if (engine.refuse) throw new Error("Refus de Tchap");
};

vi.mock("./demo", () => ({
  createDemoBackend: (): Backend =>
    new Proxy(
      {
        mode: "demo",
        on: async () => () => {},
        sessionState: async () => ({ kind: "ready", userId: "@moi:exemple.org", displayName: "Moi", avatar: null, verified: true }),
        roomsSnapshot: async () => ({
          teams: [],
          channels: [],
          sections: [projets()],
          sectionOrder: [PROJETS, "channels"],
        }),
        threadsParticipated: async () => ({ items: [], loading: false }),
        savedMessages: async () => [],
        createSection: answer,
        renameSection: answer,
        deleteSection: answer,
        setSectionOrder: answer,
      } as Record<string, unknown>,
      { get: (target, name: string) => (name in target ? target[name] : async () => undefined) },
    ) as unknown as Backend,
}));

const { createSection, deleteSection, enterDemo, getState, moveSection, renameSection, setState } = await import("./store");

/** Ce qui se dit dans les trois secondes. Une phrase redite s’efface d’abord 100 ms : elle compte deux fois. */
async function heard(): Promise<string[]> {
  const said: string[] = [];
  let last: string | null = null;
  for (let at = 0; at < 3_000; at += 50) {
    const { spoken } = getState();
    if (spoken && spoken !== last) said.push(spoken);
    last = spoken;
    await vi.advanceTimersByTimeAsync(50);
  }
  return said;
}

beforeEach(async () => {
  vi.useFakeTimers();
  vi.stubGlobal("window", globalThis);
  vi.stubGlobal("document", { hasFocus: () => true });
  engine.refuse = false;
  const started = enterDemo();
  await vi.advanceTimersByTimeAsync(2_000);
  await started;
  // Le cas d’avant a pu la renommer ou la supprimer.
  setState({ sections: [projets()], sectionOrder: [PROJETS, "channels"], spoken: null, toast: null });
});

afterEach(async () => {
  await vi.advanceTimersByTimeAsync(10_000);
  vi.clearAllTimers();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

const gestures: [string, () => Promise<unknown>, string][] = [
  ["créer", () => createSection(" Veille ", null), "Section « Veille » créée."],
  ["renommer", () => renameSection(PROJETS, "Chantiers"), "Section « Projets » renommée « Chantiers »."],
  ["descendre", () => moveSection(PROJETS, [PROJETS, "channels"], 1), "Section « Projets » descendue d’un cran."],
  ["supprimer", () => deleteSection(PROJETS), "Section « Projets » supprimée."],
];

it.each(gestures)("%s : dit une fois, avec le nom", async (_, gesture, sentence) => {
  await gesture();
  expect(await heard()).toEqual([sentence]);
});

it.each(gestures)("%s, refusé : rien n’est dit réussi", async (_, gesture) => {
  engine.refuse = true;
  const failure = await gesture();
  // Un déplacement dit son refus dans le bandeau ; les autres, dans leur fenêtre.
  expect(failure ?? getState().toast).toContain("Refus de Tchap");
  expect(await heard()).toEqual([]);
});
