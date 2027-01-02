// Liste et recherche du sélecteur d’emoji (#264), sur un extrait des données d’emojibase.

import type { CompactEmoji } from "emojibase";
import { describe, expect, it } from "vitest";
import {
  buildEmoji,
  correctedCodeBefore,
  emojiCodeBefore,
  emojiQuery,
  keyboardEmojiForCode,
  jumboEmoji,
  onlyEmoji,
  reactionShortcut,
  searchEmoji,
  searchFold,
  toned,
  versionSamples,
} from "./emoji";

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

describe("teintes de peau (#792)", () => {
  const skin = (hexcode: string, unicode: string): CompactEmoji => ({ group: 1, hexcode, label: "", order: 0, unicode });
  const hand: CompactEmoji = {
    group: 1,
    hexcode: "1F91D",
    label: "poignée de main",
    order: 1,
    unicode: "🤝",
    skins: [
      skin("1F91D-1F3FB", "🤝🏻"),
      skin("1F91D-1F3FC", "🤝🏼"),
      skin("1F91D-1F3FD", "🤝🏽"),
      skin("1F91D-1F3FE", "🤝🏾"),
      skin("1F91D-1F3FF", "🤝🏿"),
      skin("1FAF1-1F3FB-200D-1FAF2-1F3FC", "🫱🏻‍🫲🏼"),
    ],
  };
  const thumb: CompactEmoji = {
    ...data[1],
    skins: ["1F3FB", "1F3FC", "1F3FD", "1F3FE", "1F3FF"].map((m, i) => skin(`1F44D-${m}`, "👍" + ["🏻", "🏼", "🏽", "🏾", "🏿"][i])),
  };
  const hexes = ["1F91D", "1F91D-1F3FB", "1F91D-1F3FC", "1F91D-1F3FD", "1F91D-1F3FE", "1F91D-1F3FF"];

  it("les cinq teintes d’une seule couleur, de la plus claire à la plus foncée", () => {
    const [e] = buildEmoji([hand], {}, { "3": hexes });
    expect(e.skins).toEqual(["🤝🏻", "🤝🏼", "🤝🏽", "🤝🏾", "🤝🏿"]);
  });

  it("aucune teinte si le système ne les dessine pas", () => {
    const [e] = buildEmoji([hand], {}, { "3": ["1F91D"], "14": hexes.slice(1) }, 13);
    expect(e.unicode).toBe("🤝");
    expect(e.skins).toBeUndefined();
  });

  it("toned : la teinte choisie, ou l’emoji tel quel", () => {
    const [up] = buildEmoji([thumb], {}, versions);
    const [heart] = buildEmoji([data[3]], {}, versions);
    expect(toned(up, 3)).toBe("👍🏽");
    expect(toned(up, 0)).toBe("👍");
    expect(toned(heart, 3)).toBe("❤️");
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

  it("ni dans une heure écrite avec une espace, ordinaire ou insécable (#2051)", () => {
    for (const hour of ["14 :30", "14\u00a0:30", "14\u202f:30", "à 9 :05", "14 :30h"]) {
      expect(emojiQuery(hour, hour.length), hour).toBeNull();
    }
    // Un nom en chiffres s’ouvre toujours, sauf juste après un nombre ; un autre nom, partout.
    const names = { ":100": "100", "Parfait :100": "100", "14\n:100": "100", "J’en veux 2 :po": "po", "2 :+1": "+1", "2 :8ball": "8ball" };
    for (const [text, query] of Object.entries(names)) {
      expect(emojiQuery(text, text.length), text).toEqual({ start: text.length - query.length - 1, query });
    }
  });
});

describe("emojiCodeBefore", () => {
  const all = buildEmoji(data, codes, versions);

  it("un code connu, tapé jusqu’au deux-points final, en majuscules aussi", () => {
    expect(emojiCodeBefore("Bravo :thumbsup:", 16, all)).toEqual({ start: 6, emoji: expect.objectContaining({ unicode: "👍" }) });
    expect(emojiCodeBefore(":+1:", 4, all)?.emoji.unicode).toBe("👍");
    expect(emojiCodeBefore(":HEART:", 7, all)?.emoji.unicode).toBe("❤️");
  });

  it("un code en chiffres tapé en entier, même après un nombre (#2051)", () => {
    const hundred = buildEmoji([{ group: 8, hexcode: "1F4AF", label: "cent points", order: 1, unicode: "💯" }], { "1F4AF": "100" }, { "1": ["1F4AF"] });
    expect(emojiCodeBefore("Bravo :100:", 11, hundred)?.emoji.unicode).toBe("💯");
    expect(emojiCodeBefore("20 :100:", 8, hundred)?.emoji.unicode).toBe("💯");
  });

  it("rien pour un code inconnu, collé à un mot ou dans du code", () => {
    expect(emojiCodeBefore(":licorne:", 9, all)).toBeNull();
    expect(emojiCodeBefore("a:heart:", 8, all)).toBeNull();
    expect(emojiCodeBefore("` :heart:", 9, all)).toBeNull();
  });
});

describe("correctedCodeBefore", () => {
  const all = buildEmoji(data, codes, versions);
  const typed = { start: 6, query: "thumbsup" };

  it("le code tel qu’il a été tapé, quand le clavier l’a corrigé avant le deux-points final (#227)", () => {
    expect(correctedCodeBefore("Bravo :thumbs up:", 17, typed, all)).toEqual({ start: 6, emoji: expect.objectContaining({ unicode: "👍" }) });
    expect(correctedCodeBefore("Bravo :Thumbs-up:", 17, typed, all)?.emoji.unicode).toBe("👍");
    expect(correctedCodeBefore(":thumbs up: et", 11, { start: 0, query: "thumbsup" }, all)?.emoji.unicode).toBe("👍");
  });

  it("rien si les lettres ont changé, pour un code inconnu, sans deux-points final, collé à un mot ou dans du code", () => {
    expect(correctedCodeBefore("Bravo :thumbs:", 14, typed, all)).toBeNull();
    expect(correctedCodeBefore("Bravo :licorne rose:", 20, { start: 6, query: "licornerose" }, all)).toBeNull();
    expect(correctedCodeBefore("Bravo :thumbs up", 16, typed, all)).toBeNull();
    expect(correctedCodeBefore("Bravo :thumbs\nup:", 17, typed, all)).toBeNull();
    expect(correctedCodeBefore("a:thumbs up:", 12, { start: 1, query: "thumbsup" }, all)).toBeNull();
    expect(correctedCodeBefore("` :thumbs up:", 13, { start: 2, query: "thumbsup" }, all)).toBeNull();
  });
});

describe("keyboardEmojiForCode", () => {
  it("l’emoji du clavier à la place du code : sans le deux-points ni le blanc qui le suit (#227)", () => {
    expect(keyboardEmojiForCode("Bravo : 👍", 10, { start: 6 }, " 👍")).toEqual({ start: 6, text: "👍" });
    expect(keyboardEmojiForCode(":❤️", 3, { start: 0 }, "❤️")).toEqual({ start: 0, text: "❤️" });
  });

  it("rien pour du texte, quand l’emoji ne remplace pas le code, ou collé à un mot", () => {
    expect(keyboardEmojiForCode("Bravo : merci", 13, { start: 6 }, " merci")).toBeNull();
    expect(keyboardEmojiForCode("Bravo :thumbsup👍", 17, { start: 6 }, "👍")).toBeNull();
    expect(keyboardEmojiForCode("a: 👍", 5, { start: 1 }, " 👍")).toBeNull();
  });
});

describe("onlyEmoji", () => {
  it("des emojis, avec teintes, drapeaux, séquences et touches", () => {
    for (const e of ["👍", "👍🏽", "❤️", "🇫🇷", "👨‍👩‍👧", "1️⃣", "😀😍"]) expect(onlyEmoji(e), e).toBe(true);
  });

  it("ni lettres, ni chiffres seuls, ni blancs", () => {
    for (const t of ["", "a", "12", "#", "👍 ", "👍a"]) expect(onlyEmoji(t), t).toBe(false);
  });
});

describe("jumboEmoji (#791)", () => {
  it("un à trois emojis, blancs permis entre eux", () => {
    for (const e of ["👍", " 🎉 ", "👍🏽", "🇫🇷", "👨‍👩‍👧", "1️⃣", "😀😍", "👍 👍 👍", "❤️❤️❤️"]) {
      expect(jumboEmoji(e), e).toBe(true);
    }
  });

  it("ni texte, ni plus de trois emojis", () => {
    for (const t of ["", "  ", "Bravo 👍", "👍👍👍👍", "🇫🇷🇩🇪🇮🇹🇪🇸", "12", ":)"]) expect(jumboEmoji(t), t).toBe(false);
  });
});

describe("reactionShortcut (#740)", () => {
  const all = buildEmoji(data, codes, versions);
  it("« +:code: » ou « +emoji » envoyé seul : l’emoji de la réaction", () => {
    expect(reactionShortcut("+:+1:", all)).toBe("👍");
    expect(reactionShortcut(" +:ThumbsUp: ", all)).toBe("👍");
    expect(reactionShortcut("+👍", null)).toBe("👍");
  });
  it("un message ordinaire part tel quel", () => {
    expect(reactionShortcut("+1", all)).toBeNull();
    expect(reactionShortcut("+:inconnu:", all)).toBeNull();
    expect(reactionShortcut("+:+1: merci", all)).toBeNull();
    expect(reactionShortcut("bravo :+1:", all)).toBeNull();
    expect(reactionShortcut("+", all)).toBeNull();
    // Codes pas encore chargés : rien à décider ici.
    expect(reactionShortcut("+:+1:", null)).toBeNull();
  });
});
