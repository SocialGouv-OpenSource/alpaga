import { describe, expect, it } from "vitest";
import { DEJA_OUVERT, avertissement } from "./BoutonAppel";

describe("avant de rejoindre un appel", () => {
  it("dit le nombre de participants qu'on ne verra pas, et rien d'autre", () => {
    expect(avertissement(1)).toBe(
      "1 participant passe par un autre service d’appel : vous ne le verrez pas et ne l’entendrez pas.",
    );
    expect(avertissement(3)).toBe(
      "3 participants passent par un autre service d’appel : vous ne les verrez pas et ne les entendrez pas.",
    );
  });

  it("un seul appel à la fois : dit de raccrocher d'abord", () => {
    expect(DEJA_OUVERT).toBe("Un appel est déjà ouvert. Raccrochez d’abord.");
  });
});
