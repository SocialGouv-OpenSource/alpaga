// Nombre de la pastille d'un salon (#491) : la même règle que la pastille de l'icône de
// l'app (`badge_count`, dans le moteur).

import { describe, expect, it } from "vitest";
import { everyMessageCounts, mentionCount } from "./unread";

type Counted = Parameters<typeof mentionCount>[0];
const count = (c: Partial<Counted> = {}) =>
  mentionCount({ kind: "team", notify: null, unread: false, unreadCount: 0, mentions: 0, ...c });

describe("everyMessageCounts", () => {
  it("une conversation privée, à deux ou à plusieurs, pas un canal", () => {
    expect(everyMessageCounts({ kind: "dm", notify: null })).toBe(true);
    expect(everyMessageCounts({ kind: "group", notify: null })).toBe(true);
    for (const kind of ["team", "invite", "forum"] as const) expect(everyMessageCounts({ kind, notify: null })).toBe(false);
  });

  it("le réglage du salon passe avant", () => {
    expect(everyMessageCounts({ kind: "team", notify: "all" })).toBe(true);
    expect(everyMessageCounts({ kind: "dm", notify: "mentions" })).toBe(false);
    expect(everyMessageCounts({ kind: "dm", notify: "mute" })).toBe(false);
  });
});

describe("mentionCount", () => {
  it("un canal : ses mentions, quel que soit le nombre de ses non-lus", () => {
    expect(count({ unread: true, unreadCount: 7 })).toBe(0);
    expect(count({ unread: true, unreadCount: 7, mentions: 2 })).toBe(2);
  });

  it("une conversation privée : ses messages non lus, au moins ses mentions", () => {
    expect(count({ kind: "dm" })).toBe(0);
    expect(count({ kind: "dm", unread: true, unreadCount: 3 })).toBe(3);
    expect(count({ kind: "group", unread: true, unreadCount: 3, mentions: 5 })).toBe(5);
  });

  it("une conversation non lue sans message compté : 1", () => {
    expect(count({ kind: "dm", unread: true, unreadCount: 0 })).toBe(1);
    expect(count({ kind: "dm", unread: true, unreadCount: undefined })).toBe(1);
  });

  it("en sourdine : les mentions seules", () => {
    expect(count({ kind: "dm", notify: "mute", unread: true, unreadCount: 3, mentions: 1 })).toBe(1);
  });
});
