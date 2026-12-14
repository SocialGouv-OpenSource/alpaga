// Repère « Nouveaux messages » (#358) : où le poser d'après le moteur (#366), et quand
// charger l'historique plus haut pour le trouver.

import { describe, expect, it } from "vitest";
import { MARKER_PAGES, newMessagesLine } from "./readmarker";
import type { Message } from "./types";

function msg(id: string, extra: Partial<Message> = {}): Message {
  return {
    id,
    eventId: `$${id}`,
    sender: "@karim:exemple.fr",
    senderName: "Karim Benali",
    senderAvatar: null,
    ts: 0,
    body: `Texte ${id}`,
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
    ...extra,
  };
}

const items = [msg("a"), msg("b"), msg("moi", { own: true }), msg("c"), msg("d")];
const base = { items, atStart: false, readMarker: null, unread: 2, pages: 0 };

describe("repère « Nouveaux messages » (#358)", () => {
  it("le premier message nouveau donné par le moteur", () => {
    expect(newMessagesLine({ ...base, readMarker: "c" })).toEqual({ from: "c", more: false });
  });

  it("canal lu à l'ouverture : pas de repère, même si la position lue est en retard", () => {
    expect(newMessagesLine({ ...base, readMarker: "c", unread: 0 })).toEqual({ from: null, more: false });
  });

  it("rien tant que les messages ne sont pas là", () => {
    expect(newMessagesLine({ ...base, items: [], readMarker: "c" })).toEqual({ from: null, more: false });
  });

  it("plus de non-lus que de messages des autres chargés : l'historique plus haut", () => {
    // 4 messages des autres chargés (le sien ne compte pas), 5 non-lus.
    expect(newMessagesLine({ ...base, unread: 5 })).toEqual({ from: null, more: true });
    // Les arrivées et départs ne comptent pas non plus.
    const joins = [msg("j1", { kind: "membership" }), msg("j2", { kind: "membership" }), msg("e")];
    expect(newMessagesLine({ ...base, items: joins, unread: 2 })).toEqual({ from: null, more: true });
  });

  it("toujours pas de repère au bout des pages, ou au début du canal : au-dessus du premier message", () => {
    expect(newMessagesLine({ ...base, unread: 5, pages: MARKER_PAGES })).toEqual({ from: "a", more: false });
    expect(newMessagesLine({ ...base, unread: 5, atStart: true })).toEqual({ from: "a", more: false });
  });

  it("assez de messages chargés et pas de repère : tout est lu d'après la position lue", () => {
    expect(newMessagesLine({ ...base, unread: 2 })).toEqual({ from: null, more: false });
    expect(newMessagesLine({ ...base, readMarker: "ailleurs", unread: 2 })).toEqual({ from: null, more: false });
  });
});
