// Réactions rapides et nom des réactions pour le lecteur d’écran (#299).

import { describe, expect, it } from "vitest";
import { DEFAULT_REACTIONS, quickReactions, reactionLabel, sameReaction } from "./reactions";

describe("quickReactions", () => {
  it("sans emoji récent : celles de tous les jours", () => {
    expect(quickReactions(3, [])).toEqual(["👍", "❤️", "😂"]);
    expect(quickReactions(6, [])).toEqual(DEFAULT_REACTIONS);
  });

  it("les récentes d’abord, sans doublon, même sans sélecteur de variante", () => {
    expect(quickReactions(3, ["🦄", "👍"])).toEqual(["🦄", "👍", "❤️"]);
    expect(quickReactions(3, ["❤", "🚀"])).toEqual(["❤", "🚀", "👍"]);
    expect(quickReactions(6, ["🦄", "🚀", "🎉", "👀", "✅", "🙏", "👍"])).toEqual(["🦄", "🚀", "🎉", "👀", "✅", "🙏"]);
  });

  it("❤ et ❤️ sont la même réaction", () => {
    expect(sameReaction("❤", "❤️")).toBe(true);
    expect(sameReaction("👍", "👎")).toBe(false);
  });
});

describe("reactionLabel", () => {
  it("l’emoji, le nombre, et « vous » pour sa propre réaction", () => {
    expect(reactionLabel("👍", 1, false)).toBe("👍\u00a0: 1 personne");
    expect(reactionLabel("👍", 3, false)).toBe("👍\u00a0: 3 personnes");
    expect(reactionLabel("👍", 1, true)).toBe("👍\u00a0: vous");
    expect(reactionLabel("👍", 2, true)).toBe("👍\u00a0: vous et 1 autre personne");
    expect(reactionLabel("👍", 4, true)).toBe("👍\u00a0: vous et 3 autres personnes");
  });
});
