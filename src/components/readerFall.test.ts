import { describe, expect, it } from "vitest";
import type { Message } from "../lib/types";
import { fallsBetween, readerPlaces } from "./readerFall";

/** Une conversation : un message par lettre, avec ceux qui s'y sont arrêtés. */
const conversation = (readers: Record<string, string[]>): Message[] =>
  Object.entries(readers).map(
    ([id, whos]) =>
      ({ id, readers: whos.map((userId) => ({ userId, name: userId, avatar: null })), readersCount: whos.length }) as unknown as Message,
  );

const avant = readerPlaces(conversation({ a: ["jeanne"], b: ["karim", "luc"], c: [] }));

describe("pastilles « Lu par » qui tombent (#1683)", () => {
  it("une personne qui lit plus loin tombe de son ancien message, à son rang sur le nouveau", () => {
    const items = conversation({ a: [], b: ["luc"], c: ["sophie", "jeanne", "karim"] });
    expect(fallsBetween(avant, items, 3)).toEqual([
      { from: "a", to: "c", rank: 1 },
      { from: "b", to: "c", rank: 2 },
    ]);
  });

  it("rien quand personne ne bouge, ni pour une première lecture", () => {
    expect(fallsBetween(avant, conversation({ a: ["jeanne"], b: ["karim", "luc"], c: ["sophie"] }), 3)).toEqual([]);
  });

  it("rien pour une pastille qui remonte, ni quand l'ancien message n'est plus dans la liste", () => {
    expect(fallsBetween(avant, conversation({ a: ["jeanne", "karim"], b: ["luc"] }), 3)).toEqual([]);
    expect(fallsBetween(avant, conversation({ b: ["karim", "luc"], c: ["jeanne"] }), 3)).toEqual([]);
  });

  it("une personne qui entre dans « +N » ne tombe pas ; celle qui en sort tombe", () => {
    expect(fallsBetween(avant, conversation({ a: [], b: ["karim", "luc"], c: ["sophie", "jeanne"] }), 1)).toEqual([]);
    // Luc, second sur b, était dans « +1 » au téléphone : il a sa pastille sur c.
    expect(fallsBetween(avant, conversation({ a: ["jeanne"], b: ["karim"], c: ["luc"] }), 1)).toEqual([
      { from: "b", to: "c", rank: 0 },
    ]);
  });
});
