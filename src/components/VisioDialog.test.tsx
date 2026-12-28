// @vitest-environment jsdom
// Fenêtre « Réunion Visio » ouverte avant que les messages épinglés du canal n'arrivent (#1337) : le
// bouton qui avait le focus disparaît quand une salle est déjà épinglée.
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it } from "vitest";
import type { Message } from "../lib/types";

window.matchMedia ??= ((media: string) => ({
  media,
  matches: false,
  addEventListener() {},
  removeEventListener() {},
})) as unknown as typeof window.matchMedia;

const { VisioDialog } = await import("./Dialogs");
const { setState } = await import("../lib/store");

const CANAL = "!canal:exemple.fr";
const EPINGLE = {
  id: "m1",
  eventId: "$1",
  body: "Réunion Visio du canal : https://visio.numerique.gouv.fr/abc-defg-hij",
  html: '<a href="https://visio.numerique.gouv.fr/abc-defg-hij">Réunion Visio du canal</a>',
} as Message;

let root: Root;
const bouton = (texte: string) => [...document.querySelectorAll("button")].find((b) => b.textContent === texte);
const epingles = (items: Message[]) => act(async () => setState({ pins: { [CANAL]: { items, canPin: true } } }));

beforeEach(async () => {
  (globalThis as Record<string, unknown>).IS_REACT_ACT_ENVIRONMENT = true;
  document.body.innerHTML = "<div></div>";
  root = createRoot(document.body.firstElementChild!);
  setState({ modalRoom: CANAL, pins: {} });
  await act(async () => root.render(<VisioDialog />));
});
afterEach(() => act(async () => root.unmount()));

it("la salle épinglée arrive : le focus passe au champ du lien, pas à « Fermer »", async () => {
  expect(document.activeElement).toBe(bouton("Lancer une réunion Visio"));
  await epingles([EPINGLE]);
  expect(document.body.textContent).toContain("Salle abc-defg-hij");
  expect(document.activeElement).toBe(document.getElementById("visio-link"));
});

it("elle arrive quand le focus est ailleurs dans la fenêtre : il n'y bouge pas", async () => {
  await act(async () => bouton("Annuler")!.focus());
  await epingles([EPINGLE]);
  expect(document.activeElement).toBe(bouton("Annuler"));
});
