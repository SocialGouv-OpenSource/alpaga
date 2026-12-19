// Nombre de la pastille d'un salon (#491) : la même règle que la pastille de l'icône de
// l'app (`badge_count`, dans le moteur).

import { describe, expect, it } from "vitest";
import { everyMessageCounts, mentionCount } from "./unread";

type Counted = Parameters<typeof mentionCount>[0];
const count = (c: Partial<Counted> = {}) =>
  mentionCount({ kind: "team", notify: null, unread: false, unreadCount: 0, mentions: 0, unreadThreads: [], ...c });

describe("everyMessageCounts", () => {
  it("une conversation privée, à deux ou à plusieurs, pas un canal", () => {
    expect(everyMessageCounts({ kind: "dm", notify: null })).toBe(true);
    expect(everyMessageCounts({ kind: "group", notify: null })).toBe(true);
    for (const kind of ["team", "invite", "forum"] as const) expect(everyMessageCounts({ kind, notify: null })).toBe(false);
  });

  it("« Tous les messages » ne fait pas d’un canal une conversation privée : le rouge est pour les mentions", () => {
    for (const kind of ["team", "invite", "forum"] as const) expect(everyMessageCounts({ kind, notify: "all" })).toBe(false);
    expect(everyMessageCounts({ kind: "dm", notify: "all" })).toBe(true);
  });

  it("une conversation réglée sur les mentions, ou en sourdine, compte comme un canal", () => {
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

  it("un canal réglé sur « Tous les messages » : ses mentions, comme un canal ordinaire", () => {
    expect(count({ notify: "all", unread: true, unreadCount: 4 })).toBe(0);
    expect(count({ notify: "all", unread: true, unreadCount: 4, mentions: 1 })).toBe(1);
    expect(count({ kind: "forum", notify: "all", unread: true, unreadCount: 4 })).toBe(0);
  });

  it("une conversation marquée non lue, sans message compté : aucun nombre (un point)", () => {
    expect(count({ kind: "dm", unread: true, unreadCount: 0 })).toBe(0);
    expect(count({ kind: "group", unread: true, unreadCount: undefined })).toBe(0);
    // Le moteur n’a pas encore dit ses fils.
    expect(mentionCount({ kind: "dm", notify: null, unread: true, unreadCount: 0, mentions: 0 })).toBe(0);
  });

  it("une conversation dont seule une réponse de fil est non lue : 1, un vrai message attend", () => {
    expect(count({ kind: "dm", unread: true, unreadCount: 0, unreadThreads: ["$fil"] })).toBe(1);
    expect(count({ kind: "group", unread: true, unreadCount: 0, unreadThreads: ["$a", "$b"] })).toBe(1);
    // Avec des messages comptés, leur nombre.
    expect(count({ kind: "dm", unread: true, unreadCount: 3, unreadThreads: ["$fil"] })).toBe(3);
    // Dans un canal, un fil non lu ne fait pas une mention.
    expect(count({ unread: true, unreadThreads: ["$fil"] })).toBe(0);
  });

  it("en sourdine : les mentions seules", () => {
    expect(count({ kind: "dm", notify: "mute", unread: true, unreadCount: 3, mentions: 1 })).toBe(1);
  });
});
