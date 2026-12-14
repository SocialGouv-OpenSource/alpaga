// Une seule liste des caractères invisibles et de mise en forme (#448), pour le moteur
// (src-tauri/src/texte.rs) et la page. Les trois règles de la page lui sont comparées sur
// les plans 0, 1 et 14, où sont tous ces caractères ; le moteur compare les siennes à la
// même liste, sur tous les caractères.

import { describe, expect, it } from "vitest";
import { attachmentName } from "./attachments";
import commune from "./caracteres-invisibles.json";
import { hasVisibleText, stripBidiControls } from "./format";

type Liste = "nom" | "fichier" | "sens";

/** Les plages d’une liste commune, en points de code. */
function plages(liste: Liste): [number, number][] {
  return commune[liste].map((plage) => {
    const [debut, fin = debut] = plage.split("-");
    return [parseInt(debut, 16), parseInt(fin, 16)];
  });
}

/** Les points de code des plans 0, 1 et 14, sans les demi-codets. */
function* pointsDeCode() {
  for (const plan of [0, 1, 14]) {
    for (let c = plan * 0x10000; c < (plan + 1) * 0x10000; c++) {
      if (c < 0xd800 || c > 0xdfff) yield c;
    }
  }
}

/** Les caractères sur lesquels une règle de la page et une liste commune divergent. */
function ecarts(liste: Liste, regle: (texte: string) => boolean): string[] {
  const intervalles = plages(liste);
  const trouves: string[] = [];
  for (const c of pointsDeCode()) {
    const attendu = intervalles.some(([debut, fin]) => c >= debut && c <= fin);
    if (regle(String.fromCodePoint(c)) !== attendu) trouves.push(`U+${c.toString(16).toUpperCase().padStart(4, "0")}`);
  }
  return trouves;
}

describe("liste commune des caractères invisibles (#448)", () => {
  it("noms : hasVisibleText, comme la règle readable du moteur", () => {
    expect(ecarts("nom", (texte) => !hasVisibleText(texte))).toEqual([]);
  });

  it("noms de fichiers : attachmentName, comme visible_name du moteur", () => {
    expect(ecarts("fichier", (texte) => attachmentName(texte) !== texte)).toEqual([]);
  });

  it("sens d’écriture : stripBidiControls, comme les notifications du moteur", () => {
    expect(ecarts("sens", (texte) => stripBidiControls(texte) === "")).toEqual([]);
  });
});
