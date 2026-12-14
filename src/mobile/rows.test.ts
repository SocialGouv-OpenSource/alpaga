// Rangée d'un salon dans la liste du téléphone (#410) : gras, nombre, point, sourdine.

import { describe, expect, it } from "vitest";
import { rowState } from "./rows";

const salon = (c: Partial<Parameters<typeof rowState>[0]> = {}) =>
  rowState({ unread: false, invited: false, notify: null, unreadCount: 0, mentions: 0, ...c });

describe("rowState", () => {
  it("lu : ni gras, ni pastille, ni point", () => {
    expect(salon()).toEqual({ unread: false, count: 0, mentions: 0, dot: false });
  });

  it("non lu : gras, et le nombre de ses non-lus", () => {
    expect(salon({ unread: true, unreadCount: 3 })).toEqual({ unread: true, count: 3, mentions: 0, dot: false });
  });

  it("des mentions : la pastille rouge seule", () => {
    expect(salon({ unread: true, unreadCount: 3, mentions: 1 })).toEqual({ unread: true, count: 0, mentions: 1, dot: false });
  });

  it("non lu sans nombre (réponses de fil seules) : un point", () => {
    expect(salon({ unread: true, unreadCount: 0 })).toMatchObject({ unread: true, count: 0, dot: true });
    // Nombre encore inconnu du moteur : un point aussi.
    expect(salon({ unread: true, unreadCount: undefined })).toMatchObject({ count: 0, dot: true });
  });

  it("en sourdine : en retrait, sans nombre ni point, seules les mentions (#391)", () => {
    expect(salon({ notify: "mute", unread: true, unreadCount: 5 })).toEqual({ unread: false, count: 0, mentions: 0, dot: false });
    expect(salon({ notify: "mute", unread: true, unreadCount: 5, mentions: 2 })).toEqual({
      unread: false,
      count: 0,
      mentions: 2,
      dot: false,
    });
    // « Mentions et mots-clés » ne fait pas taire la liste.
    expect(salon({ notify: "mentions", unread: true, unreadCount: 5 })).toMatchObject({ unread: true, count: 5 });
  });

  it("invitation : en gras, sans nombre", () => {
    expect(salon({ invited: true })).toMatchObject({ unread: true, count: 0 });
  });
});
