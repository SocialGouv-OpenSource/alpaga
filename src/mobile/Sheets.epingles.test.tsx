// @vitest-environment jsdom
//
// Épinglés du canal au téléphone (#957) : « Épingler au canal » ou « Retirer des épinglés » dans
// la feuille d'un message, pour qui peut épingler ; « Messages épinglés » dans la feuille du
// canal, qui ouvre leur panneau. Le moteur est celui de la démo. Données fictives uniquement.

import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { enterDemo, getState, openChannel, setState, tlKey } from "../lib/store";
import { closeSheet, openSheet } from "./nav";
import { ActionSheet } from "./Sheets";

let container: HTMLDivElement;
let root: Root;

/** Laisse passer les délais de la démo et les rendus qui suivent. */
const attendre = () => act(() => vi.advanceTimersByTimeAsync(2_000));
const libelles = () => [...container.querySelectorAll("button")].map((b) => b.textContent ?? "");
const toucher = async (texte: string) => {
  await act(async () => {
    const trouve = [...container.querySelectorAll("button")].find((b) => b.textContent === texte);
    if (!trouve) throw new Error(`pas de bouton « ${texte} » : ${libelles().join(" | ")}`);
    trouve.click();
  });
  await attendre();
};
const epingles = (canal: string) => (getState().pins[canal]?.items ?? []).map((m) => m.eventId);
/** Ce que le moteur dit du droit d'épingler dans un canal. */
const droit = (canal: string, canPin: boolean) =>
  act(async () => setState({ pins: { ...getState().pins, [canal]: { items: [], canPin, complete: true } } }));

/** Le premier message texte du canal, sa timeline chargée. */
async function premierTexte(canal: string) {
  await act(async () => {
    const ouverture = openChannel(canal, false);
    await vi.advanceTimersByTimeAsync(2_000);
    await ouverture;
  });
  const m = getState().timelines[tlKey(canal, null)]?.items.find((x) => x.eventId && x.kind === "text");
  if (!m?.eventId) throw new Error(`pas de message à épingler dans ${canal}`);
  return { id: m.id, eventId: m.eventId };
}

/** La feuille d'actions d'un message du canal. */
const feuilleDuMessage = (canal: string, id: string) =>
  act(async () => openSheet({ kind: "message", roomId: canal, threadRoot: null, messageId: id }));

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
  await act(async () => root.render(<ActionSheet />));
});

afterEach(() => {
  act(() => {
    closeSheet();
    root.unmount();
  });
  container.remove();
  vi.clearAllTimers();
  vi.useRealTimers();
});

it("« Épingler au canal » épingle le message ; la feuille d'un épinglé dit « Retirer des épinglés », qui le retire", async () => {
  const { id, eventId } = await premierTexte("general");
  expect(getState().pins["general"]?.canPin).toBe(true);
  expect(epingles("general")).not.toContain(eventId);
  await feuilleDuMessage("general", id);
  await toucher("Épingler au canal");
  expect(epingles("general")).toContain(eventId);

  await feuilleDuMessage("general", id);
  expect(libelles()).not.toContain("Épingler au canal");
  await toucher("Retirer des épinglés");
  expect(epingles("general")).not.toContain(eventId);
});

it("qui ne peut pas épingler n'a ni l'un ni l'autre dans la feuille ; le droit venu, l'action paraît", async () => {
  const { id } = await premierTexte("annonces");
  // Témoin : dans « annonces », la démo ne donne pas le droit d'épingler.
  expect(getState().pins.annonces?.canPin).toBe(false);
  await feuilleDuMessage("annonces", id);
  expect(libelles().some((l) => /épingl/.test(l))).toBe(false);

  await droit("annonces", true);
  await feuilleDuMessage("annonces", id);
  expect(libelles()).toContain("Épingler au canal");
});

it("« Messages épinglés » dans la feuille du canal ouvre leur panneau", async () => {
  await act(async () => openSheet({ kind: "channel", roomId: "general" }));
  await toucher("Messages épinglés");
  expect(getState().rhs).toEqual({ kind: "pins", roomId: "general" });
});
