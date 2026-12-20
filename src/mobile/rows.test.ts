// Rangée d'un salon dans la liste du téléphone (#410, #491) : gras, pastilles, point, sourdine.

import { describe, expect, it } from "vitest";
import { rowState, spokenRow } from "./rows";

// `Home.tsx` passe le canal entier : ses fils non lus sont là, et la règle commune les lit.
type Row = Parameters<typeof rowState>[0] & { unreadThreads?: string[] };
const row = (c: Partial<Row> = {}): Row => ({
  kind: "team",
  unread: false,
  invited: false,
  notify: null,
  unreadCount: 0,
  mentions: 0,
  ...c,
});
const salon = (c: Partial<Row> = {}) => rowState(row(c));

describe("rowState", () => {
  it("lu : ni gras, ni pastille, ni point", () => {
    expect(salon()).toEqual({ unread: false, count: 0, mentions: 0, dot: false });
    expect(salon({ kind: "dm" })).toEqual({ unread: false, count: 0, mentions: 0, dot: false });
  });

  it("canal non lu : gras, et le nombre de ses non-lus dans la pastille grise", () => {
    expect(salon({ unread: true, unreadCount: 3 })).toEqual({ unread: true, count: 3, mentions: 0, dot: false });
  });

  it("canal avec des mentions : la pastille rouge seule, qui passe avant la grise", () => {
    expect(salon({ unread: true, unreadCount: 3, mentions: 1 })).toEqual({ unread: true, count: 0, mentions: 1, dot: false });
  });

  it("canal non lu sans nombre (réponses de fil seules) : un point", () => {
    expect(salon({ unread: true, unreadCount: 0 })).toMatchObject({ unread: true, count: 0, mentions: 0, dot: true });
    // Nombre encore inconnu du moteur : un point aussi.
    expect(salon({ unread: true, unreadCount: undefined })).toMatchObject({ count: 0, mentions: 0, dot: true });
  });

  it("conversation privée, à deux ou à plusieurs : ses messages non lus dans la pastille rouge (#491)", () => {
    for (const kind of ["dm", "group"] as const) {
      expect(salon({ kind, unread: true, unreadCount: 3 })).toEqual({ unread: true, count: 0, mentions: 3, dot: false });
      // Jamais moins que ses mentions.
      expect(salon({ kind, unread: true, unreadCount: 1, mentions: 2 })).toMatchObject({ count: 0, mentions: 2 });
      // Une réponse de fil ne compte pas (#502), ni ici ni sur l'icône de l'app : marquée non
      // lue, la conversation n'a qu'un point.
      expect(salon({ kind, unread: true, unreadCount: 0, unreadThreads: ["$fil"] })).toMatchObject({
        count: 0,
        mentions: 0,
        dot: true,
      });
      // Marquée non lue, sans message compté : un point, sans nombre.
      expect(salon({ kind, unread: true, unreadCount: 0 })).toMatchObject({ count: 0, mentions: 0, dot: true });
    }
  });

  it("réglage du salon : en « Tous les messages » un canal reste un canal, en « Mentions » une conversation compte comme un canal", () => {
    // Pastille grise avec ses non-lus ; rouge pour ses mentions seulement (#491).
    expect(salon({ notify: "all", unread: true, unreadCount: 4 })).toMatchObject({ count: 4, mentions: 0 });
    expect(salon({ notify: "all", unread: true, unreadCount: 4, mentions: 1 })).toMatchObject({ count: 0, mentions: 1 });
    expect(salon({ kind: "dm", notify: "all", unread: true, unreadCount: 4 })).toMatchObject({ count: 0, mentions: 4 });
    expect(salon({ kind: "dm", notify: "mentions", unread: true, unreadCount: 4 })).toMatchObject({ count: 4, mentions: 0 });
    // « Mentions et mots-clés » ne fait pas taire la liste.
    expect(salon({ notify: "mentions", unread: true, unreadCount: 5 })).toMatchObject({ unread: true, count: 5, mentions: 0 });
  });

  it("en sourdine : en retrait, sans nombre ni point, seules les mentions (#391)", () => {
    expect(salon({ notify: "mute", unread: true, unreadCount: 5 })).toEqual({ unread: false, count: 0, mentions: 0, dot: false });
    expect(salon({ notify: "mute", unread: true, unreadCount: 5, mentions: 2 })).toEqual({
      unread: false,
      count: 0,
      mentions: 2,
      dot: false,
    });
    expect(salon({ kind: "dm", notify: "mute", unread: true, unreadCount: 5 })).toEqual({
      unread: false,
      count: 0,
      mentions: 0,
      dot: false,
    });
  });

  it("invitation : en gras, sans nombre", () => {
    expect(salon({ invited: true })).toMatchObject({ unread: true, count: 0, mentions: 0 });
    expect(salon({ kind: "dm", invited: true, unread: true })).toMatchObject({ unread: true, count: 0, mentions: 0 });
  });
});

describe("spokenRow", () => {
  it("un canal se dit tel quel : ses mentions, sinon ses non-lus", () => {
    const canal = row({ unread: true, unreadCount: 3, mentions: 1 });
    expect(spokenRow(canal)).toBe(canal);
  });

  it("une conversation privée dit le nombre de sa pastille en non-lus, pas en mentions", () => {
    expect(spokenRow(row({ kind: "dm", unread: true, unreadCount: 3, mentions: 1 }))).toMatchObject({ mentions: 0, unreadCount: 3 });
    // Une réponse de fil ne compte pas (#502) : « non lu », sans nombre, comme marquée non lue.
    expect(spokenRow(row({ kind: "group", unread: true, unreadCount: 0, unreadThreads: ["$fil"] }))).toMatchObject({
      mentions: 0,
      unreadCount: 0,
    });
    expect(spokenRow(row({ kind: "group", unread: true, unreadCount: 0 }))).toMatchObject({ mentions: 0, unreadCount: 0 });
  });

  it("une invitation se dit telle quelle", () => {
    const invitation = row({ kind: "dm", invited: true });
    expect(spokenRow(invitation)).toBe(invitation);
  });
});
