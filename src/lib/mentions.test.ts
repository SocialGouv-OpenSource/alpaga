// Mention en cours de saisie dans la zone de saisie (#22, #504).

import { describe, expect, it } from "vitest";
import { mentionQuery } from "./mentions";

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
