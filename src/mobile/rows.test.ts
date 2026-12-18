// Rangée d'un salon dans la liste du téléphone (#410, #491) : gras, pastille, point, sourdine.

import { describe, expect, it } from "vitest";
import { rowState, spokenRow } from "./rows";

type Row = Parameters<typeof rowState>[0];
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
    expect(salon()).toEqual({ unread: false, count: 0, dot: false });
    expect(salon({ kind: "dm" })).toEqual({ unread: false, count: 0, dot: false });
  });

  it("canal non lu sans mention : gras et un point, sans nombre (#491)", () => {
    expect(salon({ unread: true, unreadCount: 3 })).toEqual({ unread: true, count: 0, dot: true });
    // Réponses de fil seules, salon marqué non lu, nombre encore inconnu du moteur : de même.
    expect(salon({ unread: true, unreadCount: 0 })).toEqual({ unread: true, count: 0, dot: true });
    expect(salon({ unread: true, unreadCount: undefined })).toEqual({ unread: true, count: 0, dot: true });
  });

  it("canal avec des mentions : leur nombre dans la pastille, sans point", () => {
    expect(salon({ unread: true, unreadCount: 3, mentions: 1 })).toEqual({ unread: true, count: 1, dot: false });
  });

  it("conversation privée, à deux ou à plusieurs : le nombre de ses messages non lus (#491)", () => {
    for (const kind of ["dm", "group"] as const) {
      expect(salon({ kind, unread: true, unreadCount: 3 })).toEqual({ unread: true, count: 3, dot: false });
      // Jamais moins que ses mentions.
      expect(salon({ kind, unread: true, unreadCount: 1, mentions: 2 })).toMatchObject({ count: 2, dot: false });
      // Non lue sans message compté (réponse de fil seule, marquée non lue) : 1, comme sur l'icône de l'app.
      expect(salon({ kind, unread: true, unreadCount: 0 })).toMatchObject({ count: 1, dot: false });
    }
  });

  it("réglage du salon : « Tous les messages » compte comme une conversation, « Mentions » comme un canal", () => {
    expect(salon({ notify: "all", unread: true, unreadCount: 4 })).toMatchObject({ count: 4, dot: false });
    expect(salon({ kind: "dm", notify: "mentions", unread: true, unreadCount: 4 })).toMatchObject({ count: 0, dot: true });
    expect(salon({ notify: "mentions", unread: true, unreadCount: 5 })).toMatchObject({ unread: true, count: 0, dot: true });
  });

  it("en sourdine : en retrait, sans point, seules les mentions (#391)", () => {
    expect(salon({ notify: "mute", unread: true, unreadCount: 5 })).toEqual({ unread: false, count: 0, dot: false });
    expect(salon({ notify: "mute", unread: true, unreadCount: 5, mentions: 2 })).toEqual({ unread: false, count: 2, dot: false });
    expect(salon({ kind: "dm", notify: "mute", unread: true, unreadCount: 5 })).toEqual({ unread: false, count: 0, dot: false });
  });

  it("invitation : en gras, avec un point, sans nombre", () => {
    expect(salon({ invited: true })).toEqual({ unread: true, count: 0, dot: true });
    expect(salon({ kind: "dm", invited: true, unread: true })).toEqual({ unread: true, count: 0, dot: true });
  });
});

describe("spokenRow", () => {
  it("un canal se dit tel quel : ses mentions, sinon ses non-lus", () => {
    const canal = row({ unread: true, unreadCount: 3, mentions: 1 });
    expect(spokenRow(canal)).toBe(canal);
  });

  it("une conversation privée dit le nombre de sa pastille en non-lus, pas en mentions", () => {
    expect(spokenRow(row({ kind: "dm", unread: true, unreadCount: 3, mentions: 1 }))).toMatchObject({ mentions: 0, unreadCount: 3 });
    expect(spokenRow(row({ kind: "group", unread: true, unreadCount: 0 }))).toMatchObject({ mentions: 0, unreadCount: 1 });
  });

  it("une invitation se dit telle quelle", () => {
    const invitation = row({ kind: "dm", invited: true });
    expect(spokenRow(invitation)).toBe(invitation);
  });
});
