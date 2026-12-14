// Raccourcis d’emoji (#258) : seulement un mot à lui seul, jamais dans du code.

import { describe, expect, it } from "vitest";
import { emoticonBefore, inCode } from "./emoticones";

const emoji = (text: string, end = text.length) => emoticonBefore(text, end)?.emoji ?? null;

describe("emoticonBefore", () => {
  it("en début de texte, après un blanc ou une insécable", () => {
    expect(emoticonBefore(":)", 2)).toEqual({ start: 0, end: 2, text: ":)", emoji: "🙂" });
    expect(emoticonBefore("Bonjour :)", 10)).toEqual({ start: 8, end: 10, text: ":)", emoji: "🙂" });
    expect(emoji("Merci\u00a0:)")).toBe("🙂");
    expect(emoji("Bonjour\n<3")).toBe("❤️");
    expect(emoji("a :) b", 4)).toBe("🙂");
  });

  it("les raccourcis du ticket, avec le nez et l’apostrophe courbe", () => {
    const attendus: Record<string, string> = {
      ":)": "🙂",
      ":(": "🙁",
      ":'(": "😢",
      ":’(": "😢",
      ";)": "😉",
      ":D": "😄",
      ":P": "😛",
      ":p": "😛",
      "8)": "😎",
      "<3": "❤️",
      ":-)": "🙂",
      ";-)": "😉",
      "8-)": "😎",
    };
    for (const [raccourci, attendu] of Object.entries(attendus)) expect(emoji(`ok ${raccourci}`), raccourci).toBe(attendu);
    expect(emoticonBefore("ok :-)", 6)?.text).toBe(":-)");
  });

  it("jamais au milieu d’un mot, d’un nombre ou d’une adresse", () => {
    expect(emoji("abc:)")).toBeNull();
    expect(emoji("point 18)")).toBeNull();
    expect(emoji("x:-)")).toBeNull();
    expect(emoji("https://exemple.fr/:)")).toBeNull();
    expect(emoji("ok :o")).toBeNull();
    expect(emoji("ok :d")).toBeNull();
  });

  it("jamais dans du code, en ligne ou en bloc", () => {
    expect(emoji("voir `a :)")).toBeNull();
    expect(emoji("```\na :)")).toBeNull();
    expect(emoji("voir `a` :)")).toBe("🙂");
    expect(emoji("```\nx\n```\nok :)")).toBe("🙂");
  });
});

describe("inCode", () => {
  it("compte les blocs sur tout le texte, le code en ligne sur la ligne", () => {
    expect(inCode("```js\nlet a", 10)).toBe(true);
    expect(inCode("`a`\nb", 5)).toBe(false);
    expect(inCode("`a\nb", 4)).toBe(false);
  });
});
