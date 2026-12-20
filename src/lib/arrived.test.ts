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
    expect(lastSeen([])).toEqual({ id: null, ts: 0 });
  });

  it("compte par position : un message arrivé après, même avec une heure plus ancienne (#484)", () => {
    const repere = lastSeen(vus);
    // Horloge d'un autre serveur en retard : le message arrive après « b », daté d'avant.
    expect(arrivedBelow([...vus, msg("retard", -5)], repere)).toBe(1);
    // Horloge en avance : un message vu avant le repère ne compte pas, malgré son heure.
    const avance = [msg("a", 0), msg("futur", 60), msg("b", 1)];
    expect(arrivedBelow(avance, lastSeen(avance))).toBe(0);
  });

  it("même règle dans un fil", () => {
    const fil = [msg("racine", 0, { thread: { count: 2, latestTs: T, latestSender: "Karim" } }), msg("r1", 1)];
    expect(arrivedBelow([...fil, msg("r2", 0.5)], lastSeen(fil))).toBe(1);
  });

  it("le message du repère sorti de la liste : l'heure d'envoi sert", () => {
    const repere = lastSeen(vus);
    expect(arrivedBelow([msg("b2", 1), msg("c", 2)], repere)).toBe(1);
  });
});
