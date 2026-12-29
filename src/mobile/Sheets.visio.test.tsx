// @vitest-environment jsdom
//
// Réunion Visio du canal au téléphone (#961) : dans la feuille du canal, « Rejoindre la réunion
// Visio » quand une salle est associée, sinon « Lancer une réunion Visio » ; les deux ouvrent le
// navigateur du système. Épinglés pas encore tous lus (#1382), rien ne se lance avant la fin de
// l'attente ; depuis la liste, le canal s'ouvre d'abord, ses épinglés avec lui. Le moteur est
// celui de la démo. Données fictives uniquement.

import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { enterDemo, getState, openChannel, setState, tlKey } from "../lib/store";
import { closeSheet, openSheet } from "./nav";
import { ActionSheet } from "./Sheets";

/** « migration-tchap », dans la démo : son identifiant est court, son nom affiché ne l’est pas. */
const MIGRATION = "migration";
/** La salle Visio épinglée de « migration-tchap », dans la démo. */
const SALLE = "https://visio.numerique.gouv.fr/mig-tcha-pdx";

let container: HTMLDivElement;
let root: Root;
/** Ce que l'app a ouvert dans le navigateur. */
let ouverts: string[];

/** Laisse passer les délais de la démo et les rendus qui suivent. */
const attendre = () => act(() => vi.advanceTimersByTimeAsync(2_000));
const libelles = () => [...container.querySelectorAll("button")].map((b) => b.textContent ?? "");
const feuille = () => container.querySelector<HTMLElement>('[role="dialog"]');
const bouton = (texte: string) => {
  const trouve = [...container.querySelectorAll("button")].find((b) => b.textContent === texte);
  if (!trouve) throw new Error(`pas de bouton « ${texte} » : ${libelles().join(" | ")}`);
  return trouve;
};
const toucher = async (texte: string) => {
  await act(async () => bouton(texte).click());
  await attendre();
};
const options = (roomId: string, fromList = false) =>
  act(async () => openSheet({ kind: "channel", roomId, fromList }));
const messages = (canal: string) => getState().timelines[tlKey(canal, null)]?.items ?? [];
const dernierMessage = (canal: string) => messages(canal)[messages(canal).length - 1]?.body ?? "";
/** Ouvre le canal : ses messages et ses épinglés arrivent. */
async function ouvrir(canal: string) {
  await act(async () => {
    const ouverture = openChannel(canal, false);
    await vi.advanceTimersByTimeAsync(2_000);
    await ouverture;
  });
}
/** Ce que le moteur dit des épinglés d'un canal. */
const epingles = (canal: string, items: ReturnType<typeof messages>, complete: boolean) =>
  act(async () => setState({ pins: { ...getState().pins, [canal]: { items, canPin: true, complete } } }));

beforeEach(async () => {
  (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
  vi.useFakeTimers();
  container = document.createElement("div");
  document.body.append(container);
  root = createRoot(container);
  // Hors de Tauri, « dans le navigateur » veut dire `window.open`.
  ouverts = [];
  vi.spyOn(window, "open").mockImplementation(((url: string | URL) => {
    ouverts.push(String(url));
    return null;
  }) as typeof window.open);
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
  vi.restoreAllMocks();
});

it("une salle associée : « Rejoindre la réunion Visio » l'ouvre dans le navigateur, et rien n'est lancé", async () => {
  await ouvrir(MIGRATION);
  await options(MIGRATION);
  expect(libelles()).toContain("Rejoindre la réunion Visio");
  expect(libelles()).not.toContain("Lancer une réunion Visio");
  await toucher("Rejoindre la réunion Visio");
  expect(ouverts).toEqual([SALLE]);
  expect(feuille()).toBeNull();
  expect(messages(MIGRATION).some((m) => /rejoignez la salle/.test(m.body))).toBe(false);
});

it("aucune salle, épinglés lus : « Lancer une réunion Visio » pose le lien d'une nouvelle salle dans le canal, et l'ouvre", async () => {
  await ouvrir("general");
  const avant = messages("general").length;
  await options("general");
  expect(libelles()).not.toContain("Rejoindre la réunion Visio");
  await toucher("Lancer une réunion Visio");
  expect(ouverts).toHaveLength(1);
  expect(ouverts[0]).toMatch(/^https:\/\/visio\.numerique\.gouv\.fr\/[a-z0-9-]+$/);
  expect(messages("general")).toHaveLength(avant + 1);
  expect(dernierMessage("general")).toContain(ouverts[0]);
  expect(dernierMessage("general")).toMatch(/rejoignez la salle/);
});

it("épinglés pas encore tous lus : la ligne est là dès l'ouverture, inactive ; une salle qui arrive, on la rejoint", async () => {
  await ouvrir(MIGRATION);
  const salleEpinglee = getState().pins[MIGRATION]?.items ?? [];
  expect(salleEpinglee.length).toBeGreaterThan(0);
  await ouvrir("general");
  await epingles("general", [], false);
  await options("general");
  // Une ligne qui paraîtrait après coup décalerait les autres sous le doigt : elle est là, inactive.
  const aLOuverture = libelles();
  const recherche = bouton("Recherche d'une réunion Visio…");
  // Inactive mais atteignable (#172) : un lecteur d'écran dit qu'elle cherche.
  expect(recherche.getAttribute("aria-disabled")).toBe("true");
  await act(async () => recherche.click());
  expect(feuille()).not.toBeNull();
  expect(messages("general").some((m) => /rejoignez la salle/.test(m.body))).toBe(false);

  await epingles("general", salleEpinglee, false);
  expect(libelles()).toHaveLength(aLOuverture.length);
  expect(libelles()).not.toContain("Recherche d'une réunion Visio…");
  await toucher("Rejoindre la réunion Visio");
  expect(ouverts).toEqual([SALLE]);
});

it("sans salle à la fin de l'attente : la ligne devient « Lancer une réunion Visio », sans en déplacer d'autre", async () => {
  await ouvrir("general");
  await epingles("general", [], false);
  await options("general");
  const aLOuverture = libelles();
  expect(aLOuverture).toContain("Recherche d'une réunion Visio…");
  await act(() => vi.advanceTimersByTimeAsync(5_500));
  expect(libelles()).toHaveLength(aLOuverture.length);
  expect(libelles()).not.toContain("Recherche d'une réunion Visio…");
  await toucher("Lancer une réunion Visio");
  expect(ouverts).toHaveLength(1);
  expect(dernierMessage("general")).toContain(ouverts[0]);
});

it("depuis la liste, épinglés pas encore lus : « Réunion Visio » ouvre le canal, puis sa feuille sait quoi proposer", async () => {
  // Comme avec le vrai moteur, qui lit les épinglés d'un canal quand il s'ouvre : ici, la démo les
  // donne d'emblée, on les ôte.
  const autres = { ...getState().pins };
  delete autres.general;
  await act(async () => setState({ pins: autres }));
  await options("general", true);
  // Depuis la liste, rien ne se lit : le délai de cinq secondes n'y propose pas « Lancer », qui
  // créerait une seconde salle dans un canal qui en a peut-être une.
  await act(() => vi.advanceTimersByTimeAsync(5_500));
  expect(libelles()).toContain("Réunion Visio");
  expect(libelles()).not.toContain("Lancer une réunion Visio");
  await toucher("Réunion Visio");
  expect(ouverts).toEqual([]);
  expect(feuille()).not.toBeNull();
  // Le canal ouvert, ses épinglés sont lus : sans salle, on peut en lancer une.
  await toucher("Lancer une réunion Visio");
  expect(ouverts).toHaveLength(1);
  expect(dernierMessage("general")).toContain(ouverts[0]);
});
