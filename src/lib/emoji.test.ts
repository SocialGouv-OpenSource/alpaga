// Liste et recherche du sélecteur d’emoji (#264), sur un extrait des données d’emojibase.

import type { CompactEmoji } from "emojibase";
import { describe, expect, it } from "vitest";
import { buildEmoji, searchEmoji, searchFold } from "./emoji";

const data: CompactEmoji[] = [
  { group: 1, hexcode: "1F44E", label: "pouce vers le bas", order: 360, tags: ["-1", "bas", "non"], unicode: "👎" },
  { group: 1, hexcode: "1F44D", label: "pouce vers le haut", order: 354, tags: ["+1", "OK", "d’accord", "super"], unicode: "👍" },
  { group: 0, hexcode: "2764", label: "cœur rouge", order: 155, tags: ["amour", "cœur"], unicode: "❤️" },
  { group: 0, hexcode: "1FAE0", label: "visage qui fond", order: 60, tags: ["chaleur", "fondre"], unicode: "🫠" },
  { group: 2, hexcode: "1F3FB", label: "peau claire", order: 9000, unicode: "🏻" },
  { hexcode: "1F1E6", label: "indicateur régional A", unicode: "🇦" },
];
const codes = { "1F44D": ["+1", "thumbsup"], "1F44E": ["-1", "thumbsdown"], "2764": "heart" };
const versions = { "1": ["1F44D", "1F44E", "2764"], "14": ["1FAE0"] };

describe("buildEmoji", () => {
  it("dans l’ordre d’Unicode, sans composants ni emoji sans catégorie", () => {
    expect(buildEmoji(data, codes, versions).map((e) => e.unicode)).toEqual(["🫠", "❤️", "👍", "👎"]);
  });

  it("sans les emojis plus récents que le système", () => {
    expect(buildEmoji(data, codes, versions, 13.1).map((e) => e.unicode)).toEqual(["❤️", "👍", "👎"]);
  });

  it("codes à la Mattermost, mots pliés pour la recherche", () => {
    const pouce = buildEmoji(data, codes, versions).find((e) => e.unicode === "👍");
    expect(pouce?.codes).toEqual(["+1", "thumbsup"]);
    expect(pouce?.tags).toContain("accord");
    expect(buildEmoji(data, codes, versions).find((e) => e.unicode === "❤️")?.name).toEqual(["coeur", "rouge"]);
  });
});

describe("searchEmoji", () => {
  const all = buildEmoji(data, codes, versions);
  const found = (query: string) => searchEmoji(all, query).map((e) => e.unicode);

  it("le début du nom d’abord, puis un mot du nom, puis les mots-clés", () => {
    expect(found("pouce")).toEqual(["👍", "👎"]);
    expect(found("haut")).toEqual(["👍"]);
    expect(found("super")).toEqual(["👍"]);
  });

  it("sans accents ni majuscules, « coeur » comme « cœur »", () => {
    expect(found("Coeur")).toEqual(["❤️"]);
    expect(found("COEUR rou")).toEqual(["❤️"]);
    expect(searchFold("Cœur Éclaté")).toBe("coeur eclate");
  });

  it("les codes de Mattermost, avec ou sans deux-points", () => {
    expect(found(":thumbsup:")).toEqual(["👍"]);
    expect(found("+1")).toEqual(["👍"]);
    expect(found("heart")).toEqual(["❤️"]);
  });

  it("rien pour une recherche vide ou sans réponse", () => {
    expect(found("  ")).toEqual([]);
    expect(found("licorne")).toEqual([]);
  });
});
