// Liste des mentions (#1181) : comme dans Element, elle propose les invités d'un canal, et un
// changement de membres venu de la synchronisation (invitation faite ailleurs, invitation
// acceptée, départ) la fait relire. Sans changement, elle reste en mémoire.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Backend, BackendEvents, Member, Members, Message } from "./types";

const ROOM = "!canal:exemple.org";

/** Ce que le store a branché sur le faux moteur. */
let events: BackendEvents | null = null;
/** Membres que le faux moteur rend, et le nombre de lectures. */
let seats: Member[] = [];
let reads = 0;

const member = (userId: string, name: string, invited = false): Member => ({
  userId,
  name,
  avatar: null,
  role: "member",
  invited,
  external: false,
  canChangeRole: false,
  canRemove: false,
});

const item = (id: string, kind: Message["kind"], body: string): Message => ({
  id,
  eventId: `$${id}`,
  sender: "@alice:exemple.org",
  senderName: "Alice",
  senderAvatar: null,
  ts: 1_000,
  body,
  html: null,
  kind,
  attachment: null,
  own: false,
  highlighted: false,
  edited: false,
  reactions: [],
  thread: null,
  sendState: null,
  readers: [],
  readersCount: 0,
});

/** Le moteur envoie les messages du canal, du plus ancien au plus récent. */
const emit = (items: Message[], threadRoot: string | null = null) =>
  events?.timeline({ roomId: ROOM, threadRoot, items, atStart: true });

vi.mock("./demo", () => ({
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
        savedMessages: async () => [],
        members: async (): Promise<Members> => {
          reads++;
          return {
            members: seats.map((m) => ({ ...m })),
            canInvite: true,
            externalAllowed: false,
            direct: false,
            canOpenToExternals: false,
            myRole: "moderator",
            canMentionRoom: true,
          };
        },
      } as Record<string, unknown>,
      { get: (target, name: string) => (name in target ? target[name] : async () => undefined) },
    ) as unknown as Backend,
}));

const { enterDemo, getState, loadMentionable } = await import("./store");

/** Les personnes que la liste des mentions connaît pour le canal. */
const people = () => (getState().mentionable[ROOM]?.people ?? []).map((m) => `${m.name}${m.invited ? " (invitée)" : ""}`);

describe("liste des mentions : invités et changements de membres (#1181)", () => {
  beforeEach(async () => {
    vi.useFakeTimers();
    vi.stubGlobal("window", globalThis);
    vi.stubGlobal("document", { hasFocus: () => false });
    seats = [member("@moi:exemple.org", "Moi"), member("@alice:exemple.org", "Alice")];
    reads = 0;
    const started = enterDemo();
    await vi.advanceTimersByTimeAsync(2_000);
    await started;
  });

  afterEach(() => {
    vi.clearAllTimers();
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  it("propose les invités, comme Element", async () => {
    seats.push(member("@bob:exemple.org", "Bob", true));
    await loadMentionable(ROOM);
    expect(people()).toEqual(["Moi", "Alice", "Bob (invitée)"]);
  });

  it("relit la liste après un changement de membres venu de la synchronisation, pas sans", async () => {
    emit([item("a", "text", "bonjour")]);
    await loadMentionable(ROOM);
    expect(reads).toBe(1);

    // Un message de plus, sans changement de membres : la liste reste en mémoire.
    emit([item("a", "text", "bonjour"), item("b", "text", "ça va ?")]);
    await loadMentionable(ROOM);
    expect(reads).toBe(1);

    // Bob est invité depuis un autre client : la synchronisation l'apporte dans le fil.
    seats.push(member("@bob:exemple.org", "Bob", true));
    emit([item("a", "text", "bonjour"), item("b", "text", "ça va ?"), item("c", "membership", "Bob a été invité")]);
    await loadMentionable(ROOM);
    expect(reads).toBe(2);
    expect(people()).toEqual(["Moi", "Alice", "Bob (invitée)"]);

    // Le même changement, renvoyé avec un message de plus, ne fait pas relire.
    emit([
      item("a", "text", "bonjour"),
      item("b", "text", "ça va ?"),
      item("c", "membership", "Bob a été invité"),
      item("d", "text", "bienvenue"),
    ]);
    await loadMentionable(ROOM);
    expect(reads).toBe(2);

    // Bob accepte : il rejoint le canal.
    seats = seats.map((m) => (m.userId === "@bob:exemple.org" ? { ...m, invited: false } : m));
    emit([
      item("a", "text", "bonjour"),
      item("b", "text", "ça va ?"),
      item("c", "membership", "Bob a été invité"),
      item("d", "text", "bienvenue"),
      item("e", "membership", "Bob a rejoint le canal"),
    ]);
    await loadMentionable(ROOM);
    expect(reads).toBe(3);
    expect(people()).toEqual(["Moi", "Alice", "Bob"]);
  });
});
