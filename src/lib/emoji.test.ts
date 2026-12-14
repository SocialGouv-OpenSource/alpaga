// Liste et recherche du sélecteur d’emoji (#264), sur un extrait des données d’emojibase.

import type { CompactEmoji } from "emojibase";
import { describe, expect, it } from "vitest";
import { buildEmoji, emojiCodeBefore, emojiQuery, searchEmoji, searchFold, versionSamples } from "./emoji";

const data: CompactEmoji[] = [
  { group: 1, hexcode: "1F44E", label: "pouce vers le bas", order: 360, tags: ["-1", "bas", "non"], unicode: "👎" },
  { group: 1, hexcode: "1F44D", label: "pouce vers le haut", order: 354, tags: ["+1", "OK", "d’accord", "super"], unicode: "👍" },
  { group: 1, hexcode: "1F90F", label: "pouce et index rapprochés", order: 268, tags: ["petite quantité"], unicode: "🤏" },
  { group: 0, hexcode: "2764", label: "cœur rouge", order: 155, tags: ["amour", "cœur"], unicode: "❤️" },
  { group: 0, hexcode: "1FAE0", label: "visage qui fond", order: 60, tags: ["chaleur", "fondre"], unicode: "🫠" },
  { group: 2, hexcode: "1F3FB", label: "peau claire", order: 9000, unicode: "🏻" },
  { hexcode: "1F1E6", label: "indicateur régional A", unicode: "🇦" },
];
const codes = { "1F44D": ["+1", "thumbsup"], "1F44E": ["-1", "thumbsdown"], "2764": "heart" };
const versions = { "1": ["1F44D", "1F44E", "2764"], "12": ["1F90F"], "14": ["1FAE0"] };

describe("buildEmoji", () => {
  it("dans l’ordre d’Unicode, sans composants ni emoji sans catégorie", () => {
    expect(buildEmoji(data, codes, versions).map((e) => e.unicode)).toEqual(["🫠", "❤️", "🤏", "👍", "👎"]);
  });

  it("sans les emojis plus récents que le système", () => {
    expect(buildEmoji(data, codes, versions, 13.1).map((e) => e.unicode)).toEqual(["❤️", "🤏", "👍", "👎"]);
    expect(buildEmoji(data, codes, versions, 11).map((e) => e.unicode)).toEqual(["❤️", "👍", "👎"]);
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
    expect(found("pouce")).toEqual(["👍", "👎", "🤏"]);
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

  it("à égalité, les récents et les courants d’abord", () => {
    expect(searchEmoji(all, "pouce", 135, ["👎"]).map((e) => e.unicode)).toEqual(["👎", "👍", "🤏"]);
    expect(searchEmoji(all, "pouce", 135, ["🤏", "👎"]).map((e) => e.unicode)).toEqual(["🤏", "👎", "👍"]);
  });

  it("à égalité, les plus anciens d’abord : 🤏 (Emoji 12) après 👍 (Emoji 0.6)", () => {
    expect(found("pouce").indexOf("🤏")).toBeGreaterThan(found("pouce").indexOf("👍"));
    expect(found("pouce et")).toEqual(["🤏"]);
  });
});

describe("versionSamples", () => {
  const extrait: CompactEmoji[] = [
    { group: 8, hexcode: "265F", label: "pion d’échec", order: 4000, unicode: "♟️" },
    { group: 1, hexcode: "1F468-200D-1F9B0", label: "homme : cheveux roux", order: 500, unicode: "👨‍🦰" },
    { group: 3, hexcode: "1F99D", label: "raton laveur", order: 600, unicode: "🦝" },
    { group: 0, hexcode: "1F970", label: "visage souriant avec cœurs", order: 20, unicode: "🥰" },
    { group: 9, hexcode: "1F3F4-200D-2620-FE0F", label: "drapeau de pirate", order: 5000, unicode: "🏴‍☠️" },
  ];

  it("les visages d’abord, d’un seul caractère si possible, jamais un symbole ni un drapeau", () => {
    const onze = ["265F", "1F468-200D-1F9B0", "1F99D", "1F970", "1F3F4-200D-2620-FE0F"];
    expect(versionSamples(extrait, { "11": onze })).toEqual([[11, ["🥰", "🦝", "👨‍🦰"]]]);
    expect(versionSamples(extrait, { "11": ["265F"] })).toEqual([]);
  });

  it("dans les données d’emojibase, ♟️, gris, n’est plus témoin de rien", async () => {
    const { default: all } = await import("emojibase-data/fr/compact.json");
    const { default: byVersion } = await import("emojibase-data/versions/emoji.json");
    const samples = new Map(versionSamples(all, byVersion));
    expect(samples.get(11)?.[0]).toBe("🥰");
    expect([...samples.values()].flat()).not.toContain("♟️");
  });
});

describe("emojiQuery", () => {
  it("un deux-points en début de mot, puis deux lettres au moins", () => {
    expect(emojiQuery("Bravo :pou", 10)).toEqual({ start: 6, query: "pou" });
    expect(emojiQuery(":+1", 3)).toEqual({ start: 0, query: "+1" });
    expect(emojiQuery("(:smile", 7)).toEqual({ start: 1, query: "smile" });
    expect(emojiQuery("Bravo :p", 8)).toBeNull();
  });

  it("jamais dans une heure, une adresse, un mot ou du code, ni après un blanc", () => {
    expect(emojiQuery("à 10:30", 7)).toBeNull();
    expect(emojiQuery("https://exemple.fr", 10)).toBeNull();
    expect(emojiQuery("note:po", 7)).toBeNull();
    expect(emojiQuery("`a :po", 6)).toBeNull();
    expect(emojiQuery("Bravo :pou ce", 13)).toBeNull();
  });
});

describe("emojiCodeBefore", () => {
  const all = buildEmoji(data, codes, versions);

  it("un code connu, tapé jusqu’au deux-points final, en majuscules aussi", () => {
    expect(emojiCodeBefore("Bravo :thumbsup:", 16, all)).toEqual({ start: 6, emoji: expect.objectContaining({ unicode: "👍" }) });
    expect(emojiCodeBefore(":+1:", 4, all)?.emoji.unicode).toBe("👍");
    expect(emojiCodeBefore(":HEART:", 7, all)?.emoji.unicode).toBe("❤️");
  });

  it("rien pour un code inconnu, collé à un mot ou dans du code", () => {
    expect(emojiCodeBefore(":licorne:", 9, all)).toBeNull();
    expect(emojiCodeBefore("a:heart:", 8, all)).toBeNull();
    expect(emojiCodeBefore("` :heart:", 9, all)).toBeNull();
  });
});
