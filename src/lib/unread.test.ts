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
  });

  it("les réponses des fils ne comptent pas : ouvrir la conversation la marque comme lue (#502)", () => {
    // Le moteur ne rend plus non lue une conversation dont seuls des fils le sont.
    expect(count({ kind: "dm", unread: false, unreadCount: 0 })).toBe(0);
    // Une mention dans un fil garde sa pastille.
    expect(count({ kind: "dm", unread: false, unreadCount: 0, mentions: 1 })).toBe(1);
  });

  it("en sourdine : les mentions seules", () => {
    expect(count({ kind: "dm", notify: "mute", unread: true, unreadCount: 3, mentions: 1 })).toBe(1);
  });
});
