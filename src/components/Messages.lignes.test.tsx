// @vitest-environment jsdom
//
// Lignes de la conversation (#1489) : à chaque changement, le moteur renvoie tous les messages, et
// seules les lignes des messages changés se refont. Le risque est une ligne qui ne se met plus à
// jour. Après chaque changement, la conversation affichée doit donc être la même, mot pour mot,
// que la même conversation dessinée de zéro. Données fictives uniquement.

import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Backend, BackendEvents, MediaVerdict, Message } from "../lib/types";

// jsdom n'a pas `matchMedia`, que des modules lisent dès leur chargement.
const { drawn } = vi.hoisted(() => {
  window.matchMedia = (query: string) =>
    ({ matches: false, media: query, addEventListener() {}, removeEventListener() {} }) as unknown as MediaQueryList;
  return { drawn: [] as string[] };
});

const ROOM = "!canal:exemple.org";
let events: BackendEvents | null = null;
/** Réponse de l'antivirus, donnée par l'essai. */
let verdict: (v: MediaVerdict) => void = () => {};
/** Ce que la page demande pour un message refusé. */
const unsent: unknown[][] = [];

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
        avatarSrc: (mxc: string) => `https://exemple.org/${mxc.slice("mxc://".length)}`,
        mediaSrc: (eventId: string) => `https://exemple.org/${eventId}`,
        resendMessage: async (...asked: unknown[]) => {
          unsent.push(["renvoyer", ...asked]);
          throw new Error("ce message n’est plus en échec.");
        },
        discardMessage: async (...asked: unknown[]) => void unsent.push(["supprimer", ...asked]),
        mediaScan: () => new Promise<MediaVerdict>((resolve) => (verdict = resolve)),
      } as Record<string, unknown>,
      { get: (target, name: string) => (name in target ? target[name] : async () => undefined) },
    ) as unknown as Backend,
}));

// Chaque corps de message dessiné est noté : c'est ainsi que se comptent les lignes refaites.
vi.mock("../lib/markdown", async (importOriginal) => {
  const real = await importOriginal<typeof import("../lib/markdown")>();
  return {
    ...real,
    RichBody: (props: Parameters<typeof real.RichBody>[0]) => {
      drawn.push(props.body);
      return <real.RichBody {...props} />;
    },
  };
});

const { enterDemo, getState, tlKey, useStore } = await import("../lib/store");
const { MessageRows } = await import("./Messages");

const NOON = new Date(2026, 11, 22, 12, 0).getTime();
const MINUTE = 60_000;

const message = (i: number, patch: Partial<Message> = {}): Message => ({
  id: `m${i}`,
  eventId: `$m${i}`,
  sender: `@personne${i}:exemple.org`,
  senderName: `Personne ${i}`,
  senderAvatar: null,
  ts: NOON - (10 - i) * MINUTE,
  body: `texte ${i}`,
  html: null,
  kind: "text",
  attachment: null,
  own: false,
  highlighted: false,
  edited: false,
  reactions: [],
  thread: null,
  sendState: null,
  readers: [],
  readersCount: 0,
  ...patch,
});

function Conversation() {
  const items = useStore((s) => s.timelines[tlKey(ROOM, null)]?.items ?? NONE);
  // Une fonction neuve à chaque rendu, comme le canal en donne une.
  return <MessageRows roomId={ROOM} threadRoot={null} items={items} onOpenThread={() => {}} />;
}
const NONE: Message[] = [];

let container: HTMLDivElement;
let root: Root;

/** Le moteur envoie toute la liste : la page n'y reçoit que des objets neufs. */
async function receive(items: Message[]) {
  drawn.length = 0;
  await act(async () => {
    events?.timeline({ roomId: ROOM, threadRoot: null, items: structuredClone(items), atStart: true });
    await vi.advanceTimersByTimeAsync(10);
  });
}

/**
 * Ce que montre la page, une balise par ligne : sans les identifiants que React donne à chaque
 * dessin, et les attributs rangés, car leur ordre dépend de celui des changements.
 */
function html(el: HTMLElement): string {
  const copy = el.cloneNode(true) as HTMLElement;
  for (const node of copy.querySelectorAll("*")) {
    const attributes = [...node.attributes].map((a) => [a.name, a.value]).sort(([a], [b]) => (a < b ? -1 : 1));
    for (const [name] of attributes) node.removeAttribute(name);
    for (const [name, value] of attributes) node.setAttribute(name, value);
  }
  return copy.innerHTML.replace(/_r_[0-9a-z]+_/g, "_r_").replace(/></g, ">\n<");
}

/** La même conversation, dessinée de zéro. */
async function fresh(): Promise<string> {
  const el = document.createElement("div");
  document.body.append(el);
  const other = createRoot(el);
  await act(async () => {
    other.render(<Conversation />);
    await vi.advanceTimersByTimeAsync(10);
  });
  const text = html(el);
  act(() => other.unmount());
  el.remove();
  return text;
}

beforeEach(async () => {
  (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
  vi.useFakeTimers({ now: NOON });
  container = document.createElement("div");
  document.body.append(container);
  root = createRoot(container);
  await act(async () => {
    const demo = enterDemo();
    await vi.advanceTimersByTimeAsync(100);
    await demo;
    root.render(<Conversation />);
  });
});

afterEach(() => {
  act(() => root.unmount());
  container.remove();
  vi.clearAllTimers();
  vi.useRealTimers();
});

const list = (patch: Partial<Message> = {}) => [message(0), message(1, patch), message(2)];
const smile = (count: number, mine: boolean) => ({
  key: "🙂",
  count,
  mine,
  senders: [{ userId: "@personne2:exemple.org", name: "Personne 2" }],
});
const photo = { name: "photo.png", size: 1000, mimetype: "image/png", width: 320, height: 200 };
const reader = (name: string) => ({ userId: `@${name}:exemple.org`, name, avatar: null });

/** Chaque changement d'un message déjà affiché : avant, après, et ce qui doit se voir ou s'effacer. */
const changes: Record<string, { from?: Partial<Message>; to: Partial<Message>; seen?: string; gone?: string }> = {
  "réaction ajoutée": { to: { reactions: [smile(1, false)] }, seen: "🙂" },
  "réaction retirée": { from: { reactions: [smile(1, false)] }, to: {}, gone: 'data-reaction="🙂"' },
  "réaction qui devient la vôtre": { from: { reactions: [smile(1, false)] }, to: { reactions: [smile(2, true)] }, seen: "reaction mine" },
  "message modifié": { to: { body: "texte corrigé", edited: true }, seen: "texte corrigé" },
  "mise en forme changée": { from: { html: "<p>texte 1</p>" }, to: { html: "<p>texte <strong>1</strong></p>" }, seen: "<strong>" },
  "message supprimé": { to: { kind: "redacted", body: "Message supprimé" }, seen: "Message supprimé", gone: "texte 1" },
  "accusé de lecture ajouté": { to: { readers: [reader("Camille")], readersCount: 1 }, seen: "Lu par Camille" },
  "accusé de lecture parti": { from: { readers: [reader("Camille")], readersCount: 1 }, to: {}, gone: "Lu par Camille" },
  "première réponse d'un fil": { to: { thread: { count: 1, latestTs: NOON, latestSender: "Camille" } }, seen: "1 réponse" },
  "réponse de plus dans un fil": {
    from: { thread: { count: 1, latestTs: NOON, latestSender: "Camille" } },
    to: { thread: { count: 2, latestTs: NOON, latestSender: "Camille" } },
    seen: "2 réponses",
  },
  "envoi réussi": { from: { own: true, eventId: null, sendState: "sending" }, to: { own: true }, gone: "Envoi…" },
  "envoi échoué": {
    from: { own: true, eventId: null, sendState: "sending" },
    to: { own: true, eventId: null, sendState: "failed" },
    seen: "Échec de l’envoi",
  },
  "message déchiffré après coup": {
    from: { kind: "utd", body: "Message chiffré" },
    to: { body: "texte enfin lisible" },
    seen: "texte enfin lisible",
    gone: "Message chiffré",
  },
  "nom de l'auteur": { to: { senderName: "Camille Martin" }, seen: "Camille Martin" },
  "avatar de l'auteur": { to: { senderAvatar: "mxc://exemple.org/portrait" }, seen: "https://exemple.org/exemple.org/portrait" },
  "message cité retrouvé": {
    from: { replyTo: { eventId: "$m0", sender: null, senderName: null, excerpt: null, state: "loading" } },
    to: { replyTo: { eventId: "$m0", sender: "@personne0:exemple.org", senderName: "Personne 0", excerpt: "le début", state: "ready" } },
    seen: "le début",
  },
  "vote dans un sondage": {
    from: { kind: "poll", poll: poll(1) },
    to: { kind: "poll", poll: poll(2) },
  },
  mention: { to: { highlighted: true }, seen: "highlight" },
};

function poll(votes: number): Message["poll"] {
  return {
    question: "Quel jour ?",
    disclosed: true,
    maxSelections: 1,
    answers: [
      { id: "a", text: "Lundi", votes, mine: false },
      { id: "b", text: "Mardi", votes: 0, mine: false },
    ],
    voters: votes,
    ended: false,
  };
}

describe("un message déjà affiché change (#1489)", () => {
  for (const [name, { from, to, seen, gone }] of Object.entries(changes)) {
    it(name, async () => {
      await receive(list(from));
      const before = html(container);
      await receive(list(to));
      const after = html(container);
      expect(after).not.toBe(before);
      if (seen) expect(after).toContain(seen);
      if (gone) expect(after).not.toContain(gone);
      expect(after).toBe(await fresh());
    });
  }

  it("refusé, il se renvoie ou se supprime, et un échec se dit (#1940)", async () => {
    await receive(list({ own: true, eventId: null, sendState: "failed" }));
    const bouton = (nom: string) => [...container.querySelectorAll<HTMLButtonElement>(".msg-state.failed button")].find((b) => b.textContent === nom)!;
    await act(async () => bouton("Renvoyer").click());
    expect(getState().toast).toBe("ce message n’est plus en échec.");
    await act(async () => bouton("Supprimer").click());
    expect(unsent).toEqual([["renvoyer", ROOM, null, "m1"], ["supprimer", ROOM, null, "m1"]]);
    expect(getState().spoken).toBe("Message supprimé.");
  });

  it("pièce jointe : le verdict de l'antivirus arrive sans que le message change", async () => {
    const items = list({ kind: "image", body: "photo.png", attachment: photo });
    await receive(items);
    expect(container.textContent).toContain("Analyse antivirus…");
    await receive(items);
    await act(async () => {
      verdict("clean");
      await vi.advanceTimersByTimeAsync(10);
    });
    expect(container.textContent).not.toContain("Analyse antivirus…");
    expect(container.querySelector(".msg-image img")).not.toBeNull();
    expect(html(container)).toBe(await fresh());
  });
});

describe("ce qui change autour d'un message", () => {
  const grouped = () => container.querySelector('[data-id="m1"]')?.classList.contains("grouped");

  it("un message plus ancien du même auteur arrive au-dessus : la ligne se regroupe", async () => {
    const mine = { sender: "@personne0:exemple.org", senderName: "Personne 0" };
    await receive([message(1, mine), message(2)]);
    expect(grouped()).toBe(false);
    await receive([message(0), message(1, mine), message(2)]);
    expect(grouped()).toBe(true);
    expect(html(container)).toBe(await fresh());
  });

  it("après minuit, le jour affiché change", async () => {
    await receive(list());
    expect(container.querySelector(".day")?.textContent).toBe("Aujourd’hui");
    vi.setSystemTime(NOON + 24 * 60 * MINUTE);
    await receive([...list(), message(3, { ts: NOON + 24 * 60 * MINUTE })]);
    expect([...container.querySelectorAll(".day")].map((d) => d.textContent)).toEqual(["Hier", "Aujourd’hui"]);
    expect(html(container)).toBe(await fresh());
  });

  it("l'ancienneté de la dernière réponse d'un fil suit l'heure", async () => {
    const items = list({ thread: { count: 1, latestTs: NOON, latestSender: "Camille" } });
    await receive(items);
    expect(container.textContent).toContain("Dernière réponse à l’instant");
    vi.setSystemTime(NOON + 5 * MINUTE);
    await receive([...items, message(3)]);
    expect(container.textContent).toContain("Dernière réponse il y a 5 min");
    expect(html(container)).toBe(await fresh());
  });
});

describe("les autres lignes ne se refont pas (#1489)", () => {
  it("rien n'a changé : aucune ligne refaite, et les mêmes objets", async () => {
    const items = list({ reactions: [smile(1, false)], thread: { count: 1, latestTs: NOON, latestSender: "Camille" } });
    await receive(items);
    const before = getState().timelines[tlKey(ROOM, null)].items;
    await receive(items);
    expect(drawn).toEqual([]);
    expect(getState().timelines[tlKey(ROOM, null)].items.every((m, i) => m === before[i])).toBe(true);
  });

  it("un message reçu, une page d'historique, une réaction : seulement leurs lignes", async () => {
    await receive(list());
    await receive([...list(), message(3)]);
    expect(new Set(drawn)).toEqual(new Set(["texte 3"]));
    await receive([message(-1), ...list(), message(3)]);
    expect(new Set(drawn)).toEqual(new Set(["texte -1"]));
    await receive([message(-1), ...list({ reactions: [smile(1, false)] }), message(3)]);
    expect(new Set(drawn)).toEqual(new Set(["texte 1"]));
  });
});
