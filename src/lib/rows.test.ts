// Rangées des messages, jour par jour (RGAA 9.3) : une liste par jour.

import { describe, expect, it } from "vitest";
import type { Message } from "./types";
import { buildRows, byDay } from "./rows";

const DAY = 24 * 60 * 60 * 1000;
const NOON = Date.UTC(2026, 11, 13, 11, 0);

function msg(id: string, ts: number): Message {
  return {
    id,
    eventId: `$${id}`,
    sender: "@karim:exemple.fr",
    senderName: "Karim Benali",
    senderAvatar: null,
    ts,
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
  };
}

const days = (items: Message[], after?: number) =>
  byDay(buildRows(items, after)).map(({ key, day, rows }) => ({ key, day: !!day, ids: rows.map((r) => r.key) }));

describe("messages jour par jour", () => {
  it("un groupe par jour, chacun avec son séparateur et ses messages", () => {
    const got = days([msg("a", NOON - DAY), msg("b", NOON), msg("c", NOON + 60_000)]);
    expect(got.map((d) => d.ids)).toEqual([["a"], ["b", "c"]]);
    expect(got.every((d) => d.day)).toBe(true);
  });

  it("l'historique chargé plus haut garde la clé du jour : les messages déjà là ne sont pas recréés", () => {
    const before = days([msg("b", NOON), msg("c", NOON + 60_000)]);
    const after = days([msg("a", NOON - 60_000), msg("b", NOON), msg("c", NOON + 60_000)]);
    expect(after[0].key).toBe(before[0].key);
    expect(after[0].ids).toEqual(["a", "b", "c"]);
  });

  it("les réponses d'un fil du même jour que sa racine : un groupe sans séparateur", () => {
    const got = days([msg("r1", NOON + 60_000)], NOON);
    expect(got).toEqual([{ key: "suite", day: false, ids: ["r1"] }]);
  });
});
