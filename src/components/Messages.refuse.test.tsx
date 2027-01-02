// @vitest-environment jsdom
//
// Au téléphone, « Renvoyer » et « Supprimer » partent avec l’échec (#1940) : le focus reste dans
// la conversation, sans ouvrir le clavier. Données fictives uniquement.

import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { Backend, BackendEvents, Message } from "../lib/types";

const faux = vi.hoisted(() => {
  window.matchMedia = ((query: string) => ({ matches: false, media: query, addEventListener() {}, removeEventListener() {} })) as unknown as typeof window.matchMedia;
  return { events: null as unknown, refus: false, apres: [] as unknown[] };
});
const ROOM = "!canal:exemple.org";

vi.mock("../mobile/platform", async (original) => ({ ...(await original<object>()), IS_MOBILE: true }));
vi.mock("../lib/demo", () => {
  const change = async () => {
    if (faux.refus) throw new Error("ce message n’est plus en échec.");
    // La ligne change ou part avant la réponse à la page.
    (faux.events as BackendEvents).timeline({ roomId: ROOM, threadRoot: null, items: faux.apres as Message[], atStart: true });
    await new Promise((ok) => setTimeout(ok, 20));
  };
  const backend: Record<string, unknown> = {
    mode: "demo",
    on: async (next: BackendEvents) => {
      faux.events = next;
      return () => {};
    },
    sessionState: async () => ({ kind: "ready", userId: "@moi:exemple.org", displayName: "Moi", avatar: null, verified: true }),
    roomsSnapshot: async () => ({ teams: [], channels: [], sections: [], sectionOrder: [] }),
    threadsParticipated: async () => ({ items: [], loading: false }),
    savedList: async () => [],
    resendMessage: change,
    discardMessage: change,
  };
  return {
    createDemoBackend: () =>
      new Proxy(backend, { get: (target, name: string) => (name in target ? target[name] : async () => undefined) }) as unknown as Backend,
  };
});

const { enterDemo, tlKey, useStore } = await import("../lib/store");
const { MessageRows } = await import("./Messages");

const NOON = new Date(2026, 11, 22, 12, 0).getTime();
const HOUR = 3_600_000;
const message = (i: number, ts: number, patch: Partial<Message> = {}) =>
  ({
    id: `m${i}`, eventId: `$m${i}`, sender: "@moi:exemple.org", senderName: "Moi", senderAvatar: null, ts, body: `texte ${i}`,
    html: null, kind: "text", attachment: null, own: true, highlighted: false, edited: false, reactions: [], thread: null,
    sendState: null, readers: [], readersCount: 0, ...patch,
  }) as Message;
// Le message d’avant est de la veille : un autre groupe de la liste.
const avant = message(1, NOON - 24 * HOUR);
const refuse = message(2, NOON, { eventId: null, sendState: "failed" });

const NONE: Message[] = [];
function Conversation() {
  const items = useStore((s) => s.timelines[tlKey(ROOM, null)]?.items ?? NONE);
  return <MessageRows roomId={ROOM} threadRoot={null} items={items} onOpenThread={() => {}} />;
}

let container: HTMLDivElement;
let root: Root;
const attendre = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms));
const appuyer = async (nom: string) => {
  const bouton = [...container.querySelectorAll<HTMLButtonElement>(".msg-state.failed button")].find((b) => b.textContent === nom)!;
  bouton.focus();
  await act(async () => bouton.click());
  await attendre(100);
};
/** Le message qui a le focus, par son bouton « Plus d’actions ». */
const focus = () => {
  const more = document.activeElement?.closest<HTMLElement>(".m-msg-more");
  return more?.closest<HTMLElement>(".msg")?.dataset.id ?? null;
};

beforeEach(async () => {
  (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
  vi.useFakeTimers({ now: NOON });
  faux.refus = false;
  container = document.createElement("div");
  document.body.append(container);
  root = createRoot(container);
  await act(async () => {
    const demo = enterDemo();
    await vi.advanceTimersByTimeAsync(100);
    await demo;
    root.render(<Conversation />);
  });
  await act(async () => (faux.events as BackendEvents).timeline({ roomId: ROOM, threadRoot: null, items: [avant, refuse], atStart: true }));
  await attendre(10);
});

afterEach(() => {
  act(() => root.unmount());
  container.remove();
  vi.clearAllTimers();
  vi.useRealTimers();
});

it("renvoyé : le focus va à « Plus d’actions » du même message", async () => {
  faux.apres = [avant, { ...refuse, sendState: "sending" }];
  await appuyer("Renvoyer");
  expect(container.querySelector(".msg-state.failed")).toBeNull();
  expect(focus()).toBe("m2");
});

it("supprimé : le focus va au message précédent", async () => {
  faux.apres = [avant];
  await appuyer("Supprimer");
  expect(focus()).toBe("m1");
});

it("échec : les boutons et le focus restent", async () => {
  faux.refus = true;
  await appuyer("Renvoyer");
  expect(document.activeElement?.textContent).toBe("Renvoyer");
});
