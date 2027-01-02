// @vitest-environment jsdom
//
// Recherche arrêtée avant la fin (#1829) : le panneau le dit, au lieu d’affirmer qu’aucun fichier ne
// correspond. La démo n’a pas d’index : sa réponse est remplacée ici. Données fictives.

import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { enterDemo, NO_FILTERS } from "../lib/store";
import { SearchPanel } from "./RightPanel";

const index = vi.hoisted(() => {
  // jsdom ne l’a pas ; le thème la lit dès son chargement.
  window.matchMedia = ((query: string) => ({ matches: false, media: query, addEventListener: () => {} })) as unknown as typeof window.matchMedia;
  return { partial: false };
});

vi.mock("../lib/demo", async (original) => {
  const demo = await original<typeof import("../lib/demo")>();
  return {
    ...demo,
    createDemoBackend: () => Object.assign(demo.createDemoBackend(), { searchMessages: async () => ({ hits: [], partial: index.partial }) }),
  };
});

let container: HTMLDivElement;
let root: Root;

beforeEach(async () => {
  (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
  vi.useFakeTimers();
  container = document.createElement("div");
  document.body.append(container);
  root = createRoot(container);
  await act(async () => {
    const demo = enterDemo();
    await vi.advanceTimersByTimeAsync(2_000);
    await demo;
  });
});

afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
  vi.useRealTimers();
});

const chercher = async (text: string) => {
  await act(async () => root.render(<SearchPanel filters={{ ...NO_FILTERS, text, files: true }} onChange={() => {}} />));
  await act(() => vi.advanceTimersByTimeAsync(2_000));
  return container.textContent ?? "";
};

it("arrêtée avant la fin, elle ne dit pas qu’aucun fichier ne correspond", async () => {
  index.partial = true;
  const panneau = await chercher("introuvable-un");
  expect(panneau).toContain("La recherche s’est arrêtée avant la fin");
  expect(panneau).toContain("Aucun fichier · recherche incomplète");
  expect(panneau).not.toContain("Aucun fichier ne correspond.");
});

it("menée jusqu’au bout, elle le dit comme avant", async () => {
  index.partial = false;
  const panneau = await chercher("introuvable-deux");
  expect(panneau).toContain("Aucun fichier ne correspond.");
  expect(panneau).not.toContain("arrêtée");
});
