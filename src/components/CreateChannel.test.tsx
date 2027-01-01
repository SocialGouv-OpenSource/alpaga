// @vitest-environment jsdom
// « Nouveau canal » (#1750) : le choix « Forum » dit ce qu’il implique, et ce qui part au moteur est
// ce que la fenêtre montre. Un forum n’existe que sur Tchap ; un canal d’équipe, que dans une équipe.

import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { Backend, NewChannel, SessionState, Team } from "../lib/types";

const engine = vi.hoisted(() => ({ asked: [] as unknown[] }));

vi.mock("../lib/links", async (original) => ({
  ...(await original<typeof import("../lib/links")>()),
  isTauri: () => true,
}));
vi.mock("../lib/tauri", () => ({
  createTauriBackend: (): Backend =>
    new Proxy(
      {
        mode: "tauri",
        createChannel: async (input: NewChannel) => (engine.asked.push(input), "!nouveau:exemple.fr"),
      } as Record<string, unknown>,
      { get: (target, name: string) => (name in target ? target[name] : async () => undefined) },
    ) as unknown as Backend,
}));

// jsdom n’a pas `matchMedia`, que le thème lit dès son chargement.
window.matchMedia = ((media: string) => ({ media, matches: false, addEventListener() {} })) as unknown as typeof matchMedia;
const { CreateChannelDialog } = await import("./Dialogs");
const { OTHER_TEAM, setState } = await import("../lib/store");

const TEAM = "!equipe:exemple.fr";

let root: Root;
// Espaces insécables ramenées à des espaces, pour comparer des phrases.
const text = () => (document.body.textContent ?? "").replace(/\u00a0/g, " ");
const choices = () => [...document.querySelectorAll(".choice-title")].map((title) => title.textContent);
const input = (title: string) =>
  [...document.querySelectorAll<HTMLLabelElement>("label.choice")]
    .find((label) => label.querySelector(".choice-title")?.textContent === title)!
    .querySelector("input")!;
const choose = (title: string) => act(async () => input(title).click());

async function open({ inTeam, otherServer }: { inTeam: boolean; otherServer: boolean }) {
  const session = { kind: "ready", userId: "@a:exemple.fr", displayName: "A", verified: true, otherServer };
  const team = { id: TEAM, name: "Studio", canAddChannels: true } as Team;
  setState({ session: session as unknown as SessionState, teams: [team], teamId: inTeam ? TEAM : OTHER_TEAM });
  await act(async () => root.render(<CreateChannelDialog />));
}

async function create(name: string) {
  const field = document.querySelector<HTMLInputElement>("#cname")!;
  await act(async () => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(field, name);
    field.dispatchEvent(new Event("input", { bubbles: true }));
  });
  await act(async () => document.querySelector<HTMLButtonElement>("button[type=submit]")!.click());
  return engine.asked;
}

beforeEach(() => {
  (globalThis as Record<string, unknown>).IS_REACT_ACT_ENVIRONMENT = true;
  engine.asked = [];
  document.body.innerHTML = "<div></div>";
  root = createRoot(document.body.firstElementChild!);
});
afterEach(async () => act(async () => root.unmount()));

it("dans une équipe : le forum se dit public et non chiffré, et part sans les externes cochés avant", async () => {
  await open({ inTeam: true, otherServer: false });
  expect(choices()).toEqual(["Toute l’équipe", "Sur invitation", "Forum", "Autoriser les invités externes"]);
  expect(input("Toute l’équipe").checked).toBe(true);
  expect(text()).toContain("Chiffré de bout en bout.");
  await choose("Autoriser les invités externes");

  await choose("Forum");
  expect(text()).toContain("peuvent le trouver et le rejoindre sans invitation. Il n’est pas chiffré.");
  expect(text()).toContain("N’y écrivez rien de confidentiel : les nouveaux membres voient tous les messages");
  expect(text()).not.toContain("Chiffré de bout en bout.");
  expect(choices()).not.toContain("Autoriser les invités externes");
  expect(document.querySelector("button[type=submit]")?.textContent).toBe("Créer le forum");
  expect(await create("entraide")).toEqual([
    { teamId: TEAM, name: "entraide", topic: "", access: "forum", external: false },
  ]);
});

it("hors équipe : sur invitation par défaut, ou un forum", async () => {
  await open({ inTeam: false, otherServer: false });
  expect(choices()).toEqual(["Sur invitation", "Forum", "Autoriser les invités externes"]);
  expect(input("Sur invitation").checked).toBe(true);
  await choose("Forum");
  expect(await create("entraide")).toEqual([
    { teamId: null, name: "entraide", topic: "", access: "forum", external: false },
  ]);
});

it("hors Tchap : aucun forum proposé", async () => {
  await open({ inTeam: true, otherServer: true });
  expect(choices()).toEqual(["Toute l’équipe", "Sur invitation"]);
  await act(async () => root.unmount());
  root = createRoot(document.body.firstElementChild!);
  await open({ inTeam: false, otherServer: true });
  expect(choices()).toEqual([]);
  expect(text()).toContain("Hors équipe, un canal est toujours sur invitation.");
  expect(await create("projet")).toMatchObject([{ teamId: null, access: "invite" }]);
});
