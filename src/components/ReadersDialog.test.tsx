// @vitest-environment jsdom
//
// « Lu par » (#2010) : un clic sur les pastilles, ou le menu du message, ouvre toutes les personnes
// dont la lecture s’arrête à ce message. Données fictives uniquement.

import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { Backend, BackendEvents, Message, MessageReader } from "../lib/types";

// jsdom n'a pas `matchMedia`, que des modules lisent dès leur chargement.
vi.hoisted(() => {
  window.matchMedia = (query: string) =>
    ({ matches: false, media: query, addEventListener() {}, removeEventListener() {} }) as unknown as MediaQueryList;
});

const ROOM = "!canal:exemple.org";
const TS = new Date(2027, 0, 2, 9, 30).getTime();
let events: BackendEvents | null = null;
const asked: unknown[][] = [];
let answer: () => Promise<MessageReader[]>;

const people = (n: number): MessageReader[] =>
  Array.from({ length: n }, (_, i) => ({
    userId: `@personne${i + 1}:exemple.org`,
    name: `Personne ${i + 1}`,
    avatar: null,
    // La dernière n'a pas d'heure.
    ts: i === n - 1 ? null : TS - i * 60_000,
  }));

vi.mock("../lib/demo", () => ({
  createDemoBackend: (): Backend =>
    new Proxy(
      {
        mode: "demo",
        on: async (next: BackendEvents) => {
          events = next;
          return () => {};
        },
        sessionState: async () => ({ kind: "ready", userId: "@moi:exemple.org", displayName: "Moi", avatar: null, verified: true }),
        roomsSnapshot: async () => ({ teams: [], channels: [], sections: [], sectionOrder: [] }),
        threadsParticipated: async () => ({ items: [], loading: false }),
        savedList: async () => [],
        remindersList: async () => [],
        ignoredUsers: async () => [],
        sharedRooms: async () => ({ roomIds: [], unsure: [] }),
        personEmail: async () => null,
        messageReaders: (...args: unknown[]) => {
          asked.push(args);
          return answer();
        },
      } as Record<string, unknown>,
      { get: (target, name: string) => (name in target ? target[name] : async () => undefined) },
    ) as unknown as Backend,
}));

const { enterDemo, getState, tlKey, useStore } = await import("../lib/store");
const { MessageRows } = await import("./Messages");
const { Modals } = await import("./Dialogs");

const message = (patch: Partial<Message> = {}): Message => ({
  id: "m1",
  eventId: "$m1",
  sender: "@auteur:exemple.org",
  senderName: "Auteur",
  senderAvatar: null,
  ts: TS - 3_600_000,
  body: "Bonjour",
  html: null,
  kind: "text",
  attachment: null,
  own: false,
  highlighted: false,
  edited: false,
  reactions: [],
  thread: null,
  sendState: null,
  readers: people(15).slice(0, 12).map(({ userId, name, avatar }) => ({ userId, name, avatar })),
  readersCount: 15,
  ...patch,
});

const NONE: Message[] = [];
function Page() {
  const items = useStore((s) => s.timelines[tlKey(ROOM, null)]?.items ?? NONE);
  return (
    <>
      <MessageRows roomId={ROOM} threadRoot={null} items={items} onOpenThread={() => {}} />
      <Modals />
    </>
  );
}

let container: HTMLDivElement;
let root: Root;
const wait = () => act(async () => void (await new Promise((done) => setTimeout(done, 10))));
const show = async (m: Message) => {
  await act(async () => events?.timeline({ roomId: ROOM, threadRoot: null, items: [m], atStart: true }));
  await wait();
};
const press = async (el: Element) => {
  await act(async () => (el as HTMLElement).click());
  await wait();
};
const dialog = () => document.querySelector<HTMLElement>('[role="dialog"][aria-label="Lu par"]');
const rows = () => [...(dialog()?.querySelectorAll<HTMLElement>(".reader-row") ?? [])];
const button = (name: string, within: ParentNode = document) =>
  [...within.querySelectorAll<HTMLElement>("button")].find((b) => (b.getAttribute("aria-label") ?? b.textContent) === name)!;
const pills = () => document.querySelector<HTMLElement>("button.readers")!;

beforeEach(async () => {
  (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
  asked.length = 0;
  answer = async () => people(15);
  container = document.createElement("div");
  document.body.append(container);
  root = createRoot(container);
  await act(async () => void (await enterDemo()));
  await act(async () => root.render(<Page />));
  await show(message());
});
afterEach(() => {
  act(() => root.unmount());
  container.remove();
});

it("un clic sur les pastilles ouvre toutes les personnes, avec leur heure, la plus récente d’abord", async () => {
  expect(pills().getAttribute("aria-label")).toMatch(/^Lu par Personne 1,.* et 3 autres personnes$/);
  await press(pills());
  expect(asked).toEqual([[ROOM, null, "$m1"]]);
  expect(rows().map((row) => row.querySelector(".reader-name")!.textContent)).toEqual(people(15).map((p) => p.name));
  // Une heure par personne, sauf celle dont le serveur ne l'a pas dite.
  expect(rows().filter((row) => row.querySelector("time")).length).toBe(14);
  expect(dialog()!.textContent).toContain("dont la lecture s’arrête à ce message");
});

it("les pastilles ne sont pas un arrêt de Tab : au clavier, le menu du message ouvre la liste", async () => {
  expect(pills().tabIndex).toBe(-1);
  await press(button("Plus d’actions"));
  const entry = [...document.querySelectorAll<HTMLElement>('[role="menuitem"]')].find((x) => x.textContent?.startsWith("Lu par"))!;
  expect(entry.textContent).toBe("Lu par 15 personnes");
  await press(entry);
  expect(rows()).toHaveLength(15);
});

it("un message que personne n’a lu n’a ni pastille ni entrée dans son menu", async () => {
  await show(message({ readers: [], readersCount: 0 }));
  expect(document.querySelector(".readers")).toBeNull();
  await press(button("Plus d’actions"));
  const entries = [...document.querySelectorAll('[role="menuitem"]')].map((x) => x.textContent);
  expect(entries.length).toBeGreaterThan(0);
  expect(entries.filter((text) => text?.startsWith("Lu par"))).toEqual([]);
});

it("un nom ouvre sa fiche ; « Retour à la liste », puis Échap, rendent le focus à sa ligne", async () => {
  await press(pills());
  await press(rows()[13]);
  expect(rows()).toHaveLength(0);
  expect(dialog()!.querySelector(".person-card-name")!.textContent).toBe("Personne 14");
  expect(document.activeElement).toBe(button("Retour à la liste", dialog()!));
  expect(button("Envoyer un message", dialog()!)).toBeTruthy();

  await press(button("Retour à la liste", dialog()!));
  expect(document.activeElement).toBe(rows()[13]);

  await press(rows()[2]);
  const escape = () =>
    act(async () => void document.activeElement!.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true })));
  await escape();
  expect(document.activeElement).toBe(rows()[2]);
  expect(getState().modal).toBe("message-readers");
});

it("la liste refusée le dit ; plus personne à ce message, aussi", async () => {
  answer = async () => {
    throw new Error("message introuvable");
  };
  await press(pills());
  expect(dialog()!.querySelector('[role="alert"]')!.textContent).toBe("Liste illisible\u00a0: message introuvable");
  await press(button("Fermer", dialog()!));
  expect(dialog()).toBeNull();

  answer = async () => [];
  await press(pills());
  expect(dialog()!.textContent).toContain("Plus personne ne s’arrête à ce message");
});
