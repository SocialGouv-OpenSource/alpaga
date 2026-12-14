// Messages arrivés plus bas pendant qu'on lit plus haut (#358) : ce qui compte.

import { describe, expect, it } from "vitest";
import { arrivedBelow, lastSeen } from "./arrived";
import type { Message } from "./types";

const T = Date.UTC(2026, 11, 14, 9, 0);

function msg(id: string, minutes: number, extra: Partial<Message> = {}): Message {
  return {
    id,
    eventId: `$${id}`,
    sender: "@karim:exemple.fr",
    senderName: "Karim Benali",
    senderAvatar: null,
    ts: T + minutes * 60_000,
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

describe("arrivedBelow", () => {
  const vus = [msg("a", 0), msg("b", 1)];

  it("sans repère, on est en bas : rien", () => {
    expect(arrivedBelow([...vus, msg("c", 2)], null)).toBe(0);
  });

  it("compte les messages des autres arrivés après le repère", () => {
    const repere = lastSeen(vus);
    expect(arrivedBelow(vus, repere)).toBe(0);
    expect(arrivedBelow([...vus, msg("c", 2), msg("d", 3, { kind: "image" })], repere)).toBe(2);
  });

  it("pas ses propres messages, ni les arrivées et départs, ni l'historique chargé plus haut", () => {
    const repere = lastSeen(vus);
    const apres = [
      msg("ancien", -30),
      ...vus,
      msg("moi", 2, { own: true }),
      msg("entree", 3, { kind: "membership" }),
      msg("e", 4),
    ];
    expect(arrivedBelow(apres, repere)).toBe(1);
  });

  it("liste vide : repère à zéro", () => {
    expect(lastSeen([])).toBe(0);
  });
});
