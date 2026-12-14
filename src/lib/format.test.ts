// Texte venu des autres au fil de nos phrases (#333) : ce qu'il faut isoler, et ce
// qu'on retire d'une infobulle, qui ne sait pas isoler.

import { describe, expect, it } from "vitest";
import { needsIsolation, stripBidiControls } from "./format";

describe("needsIsolation", () => {
  it("laisse tel quel le texte en lettres latines, chiffres et ponctuation compris", () => {
    const latins = ["Karim Benali", "Élodie Fontaine", "#équipe-produit", "Paul Durand (prestataire)", "Salle 4 · 12 €"];
    for (const texte of latins) expect(needsIsolation(texte), texte).toBe(false);
  });

  it("isole les lettres d'une écriture de droite à gauche", () => {
    // Arabe, hébreu, syriaque, un nom latin avec sa forme arabe, une forme de présentation arabe.
    for (const texte of ["سلمى بن علي", "נועה לוי", "ܫܠܡܐ", "Karim (كريم)", "ﻛﺮﻳﻢ"])
      expect(needsIsolation(texte), texte).toBe(true);
  });

  it("isole les caractères de contrôle du sens d'écriture, même seuls", () => {
    for (const code of [0x061c, 0x200e, 0x200f, 0x202a, 0x202b, 0x202c, 0x202d, 0x202e, 0x2066, 0x2067, 0x2068, 0x2069])
      expect(needsIsolation(`abc${String.fromCodePoint(code)}def`), code.toString(16)).toBe(true);
  });
});

describe("stripBidiControls", () => {
  it("retire les caractères de contrôle, garde les lettres", () => {
    expect(stripBidiControls("‮Karim‬ Benali")).toBe("Karim Benali");
    expect(stripBidiControls("⁧سلمى⁩ ‏بن علي")).toBe("سلمى بن علي");
    expect(stripBidiControls("Julie Moreau")).toBe("Julie Moreau");
  });
});
