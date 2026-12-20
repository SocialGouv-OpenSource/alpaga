// Mention en cours de saisie dans la zone de saisie (#22, #504).

import { describe, expect, it } from "vitest";
import { mentionQuery, mentionRanges } from "./mentions";

const at = (text: string) => mentionQuery(text, text.length);

describe("mentionQuery", () => {
  it("suit ce qui est tapé depuis « @ », jusqu’à trois mots", () => {
    expect(at("Bonjour @mar")).toEqual({ start: 8, query: "mar" });
    expect(at("@marie lef")).toEqual({ start: 0, query: "marie lef" });
    expect(at("@jean-pierre l’hôte")).toEqual({ start: 0, query: "jean-pierre l’hôte" });
    expect(at("@marie.dupont")).toEqual({ start: 0, query: "marie.dupont" });
  });

  it("s’arrête à une espace finale, un retour à la ligne ou un « @ » collé", () => {
    expect(at("@marie ")).toBeNull();
    expect(at("@marie\nlef")).toBeNull();
    expect(at("adresse@exemple")).toBeNull();
  });

  it("s’arrête à la ponctuation : une question n’est pas une recherche (#504)", () => {
    expect(at("@Marie Dupont ?")).toBeNull();
    expect(at("@Marie Dupont?")).toBeNull();
    expect(at("@Marie Dupont !")).toBeNull();
    expect(at("@Marie Dupont :")).toBeNull();
    expect(at("@Marie, tu")).toBeNull();
  });
});

describe("mentionRanges", () => {
  const refs = [
    { label: "@Marie Dupont", userId: "@marie:exemple" },
    { label: "@Marie", userId: "@autre:exemple" },
  ];

  it("repère chaque mention choisie, la plus longue d’abord", () => {
    const text = "Bonjour @Marie Dupont et @Marie !";
    expect(mentionRanges(text, refs)).toEqual([
      [8, 21],
      [25, 31],
    ]);
  });

  it("ni dans un mot plus long, ni dans le code", () => {
    expect(mentionRanges("@Marie-Claire et `@Marie` puis @Marie", refs)).toEqual([[31, 37]]);
  });

  it("rien sans mention choisie", () => {
    expect(mentionRanges("@Marie", [])).toEqual([]);
  });
});
