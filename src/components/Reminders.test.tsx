// @vitest-environment jsdom
//
// « Rappels » (#2004) : un rappel échu reste dans la liste, en tête, jusqu’à ce qu’on l’ouvre, le
// retire ou le reporte, et la liste des canaux dit qu’il y en a un. Données fictives uniquement.

import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { dueCount, enterDemo, getState, openPanel, openReminder, setState } from "../lib/store";
import type { Reminder } from "../lib/types";
import { Modals } from "./Dialogs";
import { Sidebar } from "./Navigation";
import { RightPanel } from "./RightPanel";

const faux = vi.hoisted(() => {
  // jsdom ne l’a pas ; le thème la lit dès son chargement.
  window.matchMedia = ((query: string) => ({ matches: false, media: query, addEventListener: () => {} })) as unknown as typeof window.matchMedia;
  return { liste: [] as unknown[] };
});

// Le moteur garde la liste : un rappel ajouté est à venir, comme `reminder_add`.
vi.mock("../lib/demo", async (original) => {
  const demo = await original<typeof import("../lib/demo")>();
  return {
    ...demo,
    createDemoBackend: () => {
      const backend = demo.createDemoBackend();
      const liste = () => [...faux.liste] as Reminder[];
      backend.remindersList = async () => liste();
      backend.reminderAdd = async (r) => {
        faux.liste = [...liste().filter((x) => x.key !== r.key), { ...r, due: false }].sort((a, b) => a.at - b.at);
        return liste();
      };
      backend.reminderRemove = async (key) => {
        faux.liste = liste().filter((x) => x.key !== key);
        return liste();
      };
      return backend;
    },
  };
});

const SALON = "general";
const MAINTENANT = new Date("2027-01-04T10:00:00").getTime();
const rappel = (key: string, minutes: number): Reminder => ({
  key,
  roomId: SALON,
  roomName: "général",
  threadRoot: null,
  sender: "@camille:exemple.fr",
  senderName: "Camille",
  body: `message ${key}`,
  ts: MAINTENANT - 3_600_000,
  at: MAINTENANT + minutes * 60_000,
  due: minutes <= 0,
});

let container: HTMLDivElement;
let root: Root;

const attendre = (ms = 1_000) => act(() => vi.advanceTimersByTimeAsync(ms));
const lignes = () => [...container.querySelectorAll<HTMLElement>('.rhs [role="listitem"]')];
const bouton = (dans: ParentNode, nom: RegExp) =>
  [...dans.querySelectorAll("button")].find((b) => nom.test(b.getAttribute("aria-label") ?? b.textContent ?? ""))!;
const cliquer = async (b: HTMLElement) => {
  await act(async () => {
    b.focus();
    b.click();
  });
  await attendre();
};
const cles = () => getState().reminders.map((r) => r.key);

beforeEach(async () => {
  (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
  Element.prototype.scrollIntoView ??= () => {};
  // jsdom n’a pas `CSS.escape`.
  vi.stubGlobal("CSS", { escape: (texte: string) => texte });
  vi.useFakeTimers({ now: MAINTENANT });
  faux.liste = [rappel("$echu", -30), rappel("$a-venir", 60)];
  container = document.createElement("div");
  document.body.append(container);
  root = createRoot(container);
  await act(async () => enterDemo());
  await attendre();
  setState({ modal: null });
  openPanel("reminders");
  await act(async () =>
    root.render(
      <>
        <Sidebar />
        <RightPanel />
        <Modals />
      </>,
    ),
  );
  await attendre();
});

afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

it("le rappel échu est en tête, avec son heure, et la liste des canaux le dit", () => {
  expect(lignes()).toHaveLength(2);
  expect(lignes()[0].textContent).toMatch(/Rappel échu à 09:30/);
  expect(lignes()[1].textContent).toMatch(/Rappel à 11:00/);
  expect(bouton(container.querySelector(".side")!, /^Rappels/).getAttribute("aria-label")).toBe("Rappels, 1 rappel échu");
});

it("ouvrir un rappel échu le retire ; un rappel à venir reste", async () => {
  await cliquer(lignes()[1].querySelector<HTMLElement>(".result")!);
  expect(cles()).toEqual(["$echu", "$a-venir"]);
  await cliquer(lignes()[0].querySelector<HTMLElement>(".result")!);
  expect(getState().channelId).toBe(SALON);
  expect(cles()).toEqual(["$a-venir"]);
  expect(dueCount(getState().reminders)).toBe(0);
  expect(bouton(container.querySelector(".side")!, /^Rappels/).getAttribute("aria-label")).toBeNull();
});

it("retirer un rappel échu, et le dire", async () => {
  await cliquer(bouton(lignes()[0], /^Retirer le rappel échu à 09:30/));
  expect(cles()).toEqual(["$a-venir"]);
  expect(getState().spoken).toBe("Rappel retiré.");
});

it("reporter un rappel échu : il repart à venir, à l’heure choisie, et le focus le suit", async () => {
  await cliquer(bouton(lignes()[0], /^Reporter…/));
  const fenetre = container.ownerDocument.querySelector('[role="dialog"]')!;
  expect(fenetre.textContent).toContain("Camille");
  await cliquer(bouton(fenetre, /^Dans 2 heures$/));
  expect(getState().reminders.map((r) => [r.key, !!r.due, r.at > MAINTENANT + 7_199_000])).toEqual([
    ["$a-venir", false, false],
    ["$echu", false, true],
  ]);
  expect(getState().spoken).toMatch(/^Rappel reporté à 12:00/);
  expect(lignes()[1].contains(document.activeElement)).toBe(true);
});

it("la bannière d’un rappel reporté entre-temps ouvre son message sans le retirer", async () => {
  const echu = rappel("$echu", -30);
  await cliquer(bouton(lignes()[0], /^Reporter…/));
  await cliquer(bouton(document.querySelector('[role="dialog"]')!, /^Dans 1 heure$/));
  await act(async () => openReminder(echu));
  await attendre();
  expect(cles()).toContain("$echu");
});
