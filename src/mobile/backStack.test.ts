// @vitest-environment jsdom
//
// Bouton Retour d’Android (#1905) : l’historique suit les couches ouvertes, même quand l’une se
// rouvre pendant que le recul d’une fermeture est encore en route. L’historique est celui de
// jsdom : ses reculs arrivent plus tard, comme dans un navigateur.

import { afterEach, beforeEach, expect, it, vi } from "vitest";

let closed: string[];
/** Les couches ouvertes, la dernière au-dessus. */
let layers: string[];
let stop: () => void;
let setLayers: (count: number) => void;

const rank = () => (history.state as { alpaga?: number } | null)?.alpaga ?? 0;
const open = (name: string) => {
  layers.push(name);
  setLayers(layers.length);
};
const closeTop = () => {
  const name = layers.pop();
  if (name) closed.push(name);
  setLayers(layers.length);
};
/** Laisse arriver les reculs, et les remises d’accord qui les suivent. */
const arrived = () => new Promise((done) => setTimeout(done, 50));

async function load() {
  vi.resetModules();
  const stack = await import("./backStack");
  setLayers = stack.setLayers;
  stop = stack.watchBack(closeTop);
}

beforeEach(async () => {
  history.pushState(null, "");
  closed = [];
  layers = [];
  await load();
});
afterEach(() => stop());

it("une couche fermée à l’écran retire son entrée, et n’en ferme pas une autre", async () => {
  open("canal");
  open("fil");
  expect(rank()).toBe(2);
  closeTop();
  await arrived();
  expect(rank()).toBe(1);
  expect(closed).toEqual(["fil"]);
});

it("rouverte avant que le recul arrive : elle a son entrée, et le retour la ferme", async () => {
  open("tiroir");
  closeTop();
  open("tiroir");
  await arrived();
  expect(rank()).toBe(1);
  expect(layers).toEqual(["tiroir"]);
  history.back();
  await arrived();
  expect(rank()).toBe(0);
  expect(closed).toEqual(["tiroir", "tiroir"]);
});

it("fermée, rouverte, refermée sans attendre : un seul recul, on ne sort pas de l’app", async () => {
  const go = vi.spyOn(history, "go");
  open("tiroir");
  closeTop();
  open("tiroir");
  closeTop();
  await arrived();
  expect(rank()).toBe(0);
  expect(go.mock.calls).toEqual([[-1]]);
  // Le compte est juste : la couche suivante s’ouvre et se ferme comme la première.
  open("canal");
  expect(rank()).toBe(1);
  history.back();
  await arrived();
  expect(closed).toEqual(["tiroir", "tiroir", "canal"]);
  go.mockRestore();
});

it("toutes les couches fermées d’un coup, une autre ouverte aussitôt", async () => {
  open("onglet");
  open("canal");
  open("fil");
  layers = [];
  setLayers(0);
  open("feuille");
  await arrived();
  expect(rank()).toBe(1);
  expect(closed).toEqual([]);
});

it("un retour qui découvre une autre fenêtre : elle retrouve son entrée", async () => {
  // Deux fenêtres ne comptent que pour une couche : fermer celle du dessus ne change pas le nombre.
  setLayers(1);
  let dialogs = 2;
  stop();
  const stack = await import("./backStack");
  stop = stack.watchBack(() => setLayers(--dialogs > 0 ? 1 : 0));
  history.back();
  await arrived();
  expect([dialogs, rank()]).toEqual([1, 1]);
  history.back();
  await arrived();
  expect([dialogs, rank()]).toEqual([0, 0]);
});

it("page rechargée au milieu de l’historique : on repart de là", async () => {
  open("canal");
  open("fil");
  stop();
  layers = [];
  await load();
  open("canal");
  expect(rank()).toBe(3);
  history.back();
  await arrived();
  expect(rank()).toBe(2);
  expect(closed).toEqual(["canal"]);
});
