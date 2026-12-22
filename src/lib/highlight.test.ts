// @vitest-environment jsdom
// Coloration syntaxique des blocs de code (#969) : ce que le coloriseur rend à la page, et
// ce qu'il ne colore pas. Le code affiché reste celui du message, au caractère près.

import { describe, expect, it } from "vitest";
import { HIGHLIGHT_MAX_CHARS, highlight } from "./highlight";

const text = (tokens: { text: string }[] | null) => tokens?.map((token) => token.text).join("");
const kinds = (tokens: { text: string; kind: string | null }[] | null) =>
  Object.fromEntries((tokens ?? []).filter((token) => token.kind).map((token) => [token.text, token.kind]));

describe("coloration du code (#969)", () => {
  it("découpe le code d'un langage annoncé, sans en changer un caractère", () => {
    const code = 'const salut = "Bonjour";\n// un commentaire\nreturn 42;';
    const tokens = highlight(code, "js");
    expect(text(tokens)).toBe(code);
    expect(kinds(tokens)).toMatchObject({
      const: "hljs-keyword",
      '"Bonjour"': "hljs-string",
      "// un commentaire": "hljs-comment",
      "42": "hljs-number",
    });
  });

  it("connaît les langages courants et leurs autres noms, quelle que soit la casse", () => {
    for (const lang of ["javascript", "ts", "py", "sh", "html", "yml", "toml", "rs", "SQL", "Json", "diff"]) {
      expect(highlight("a = 1", lang), lang).not.toBeNull();
    }
  });

  it("laisse tel quel un langage inconnu, et un code trop long", () => {
    expect(highlight("PRINT 1", "cobol")).toBeNull();
    expect(highlight("texte", "plaintext")).toBeNull();
    expect(highlight("x".repeat(HIGHLIGHT_MAX_CHARS + 1), "js")).toBeNull();
    expect(highlight("x".repeat(HIGHLIGHT_MAX_CHARS), "js")).not.toBeNull();
  });

  it("ne rend que du texte et des classes hljs-, même pour du code qui ressemble à une page", () => {
    const code = '<img src=x onerror="alert(1)">\n<script>alert("</span><b>gras</b>")</script>\n&lt;déjà échappé&gt;';
    for (const lang of ["html", "js", "markdown"]) {
      const tokens = highlight(code, lang);
      expect(text(tokens), lang).toBe(code);
      for (const token of tokens ?? []) expect(token.kind ?? "hljs-texte", lang).toMatch(/^hljs-[a-z0-9_-]+$/);
    }
  });

  it("garde les blancs et les lignes vides", () => {
    const code = "def f():\n\n    return  1\n\t# fin\n";
    expect(text(highlight(code, "python"))).toBe(code);
  });
});
