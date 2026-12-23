// Les cases des onglets dans les réglages.

import { renderToStaticMarkup } from "react-dom/server";
import { expect, it } from "vitest";
import { CasesOnglets, Ouvrir } from "./CasesOnglets";

it("sans intégration, les réglages ne montrent rien de plus", () => {
  expect(renderToStaticMarkup(<CasesOnglets />)).toBe("");
});

it("un onglet fermé se rouvre depuis les réglages, par son nom", () => {
  const c = { cle: "notes", titre: "Notes (essai)", description: "", actif: true, onglet: "Notes" };
  expect(renderToStaticMarkup(<Ouvrir c={c} />)).toMatch(/<button type="button"[^>]*>Ouvrir Notes<\/button>/);
});
