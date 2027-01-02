// @vitest-environment jsdom
// Fenêtre « Réunion Visio » ouverte avant que les messages épinglés du canal n'arrivent (#1337,
// #1382) : tant qu'on ne sait pas, rien ne propose de lancer une salle et le focus est au champ du
// lien ; la salle arrive, il n'en bouge pas — jamais vers « Fermer ».
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { Message } from "../lib/types";

window.matchMedia ??= ((media: string) => ({
  media,
  matches: false,
  addEventListener() {},
  removeEventListener() {},
})) as unknown as typeof window.matchMedia;

const { VisioDialog } = await import("./Dialogs");
const { getState, setState } = await import("../lib/store");

const CANAL = "!canal:exemple.fr";
const EPINGLE = {
  id: "m1",
  eventId: "$1",
  body: "Réunion Visio du canal : https://visio.numerique.gouv.fr/abc-defg-hij",
  html: '<a href="https://visio.numerique.gouv.fr/abc-defg-hij">Réunion Visio du canal</a>',
} as Message;

let root: Root;
const bouton = (texte: string) => [...document.querySelectorAll("button")].find((b) => b.textContent === texte);
const epingles = (items: Message[]) =>
  act(async () => setState({ pins: { [CANAL]: { items, canPin: true, complete: true } } }));
const champ = () => document.getElementById("visio-link");

beforeEach(async () => {
  vi.useFakeTimers();
  (globalThis as Record<string, unknown>).IS_REACT_ACT_ENVIRONMENT = true;
  document.body.innerHTML = "<div></div>";
  root = createRoot(document.body.firstElementChild!);
  setState({ modalRoom: CANAL, pins: {} });
  await act(async () => root.render(<VisioDialog />));
});
// Une phrase déjà dite se réécrit 100 ms plus tard (`announce`) : arrêtée ici, elle ne part pas après
// la fin du fichier, la fenêtre de jsdom déjà démontée (« window is not defined », #1787).
afterEach(async () => {
  await act(async () => root.unmount());
  vi.clearAllTimers();
  vi.useRealTimers();
});

it("ouverte avant les épinglés : rien ne propose de lancer, le focus est au champ du lien et y reste", async () => {
  expect(bouton("Lancer une réunion Visio")).toBeUndefined();
  expect(document.activeElement).toBe(champ());
  await epingles([EPINGLE]);
  expect(document.body.textContent).toContain("Salle abc-defg-hij");
  expect(document.activeElement).toBe(champ());
});

it("la salle arrive quand le focus est ailleurs dans la fenêtre : il n'y bouge pas", async () => {
  await act(async () => bouton("Annuler")!.focus());
  await epingles([EPINGLE]);
  expect(document.activeElement).toBe(bouton("Annuler"));
});

it("un message s’épingle pendant que « Lancer » a le focus : il ne disparaît pas, et le focus ne bouge pas", async () => {
  // Lecture finie et aucune salle à l’ouverture : « Lancer » a le focus.
  await act(async () => root.unmount());
  root = createRoot(document.body.firstElementChild!);
  setState({ modalRoom: CANAL, pins: { [CANAL]: { items: [], canPin: true, complete: true } } });
  await act(async () => root.render(<VisioDialog />));
  expect(document.activeElement).toBe(bouton("Lancer une réunion Visio"));
  // Un message s’épingle : sa lecture se dit un instant inachevée.
  await act(async () => setState({ pins: { [CANAL]: { items: [], canPin: true, complete: false } } }));
  expect(bouton("Lancer une réunion Visio")).toBeDefined();
  expect(document.activeElement).toBe(bouton("Lancer une réunion Visio"));
  // C’est une salle : « Lancer » cède la place, « Rejoindre » prend le focus.
  await epingles([EPINGLE]);
  expect(document.activeElement).toBe(bouton("Rejoindre"));
});

/** Ce que l'app dit en ce moment à un lecteur d'écran. */
const dit = () => getState().spoken;
const passer = (ms: number) => act(async () => void vi.advanceTimersByTime(ms));
const AUCUNE_SALLE = "Vous pouvez lancer une réunion Visio.";

it("la recherche finit tout de suite : seul son résultat se dit (#1870)", async () => {
  await passer(400);
  await epingles([]);
  await passer(0);
  expect(dit()).toBe(AUCUNE_SALLE);
  await passer(3000);
  expect(dit()).toBe(AUCUNE_SALLE);
});

it("la recherche vient d'être dite : son résultat attend qu'elle soit lue (#1870)", async () => {
  await passer(500);
  expect(dit()).toContain("Recherche d’une salle Visio");
  await passer(150);
  await epingles([]);
  // L'écran n'attend pas.
  expect(bouton("Lancer une réunion Visio")).toBeDefined();
  await passer(2300);
  expect(dit()).toContain("Recherche d’une salle Visio");
  await passer(100);
  expect(dit()).toBe(AUCUNE_SALLE);
});

it("la fenêtre fermée avant le résultat : il ne se dit pas (#1870)", async () => {
  await passer(600);
  await epingles([]);
  await act(async () => root.render(null));
  await passer(3000);
  expect(dit()).not.toBe(AUCUNE_SALLE);
});
