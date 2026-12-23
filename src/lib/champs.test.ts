// Rien de ce qui est tapé dans Alpaga ne doit rester dans le profil de la WebView (#1129).
// Sous Windows, WebView2 propose et garde, hors de la base chiffrée, les mots tapés dans les
// champs. Deux protections, toutes deux vérifiées ici : le réglage de la fenêtre, qui coupe
// cette saisie automatique, et `autoComplete="off"` sur chaque champ où l'on tape.
//
// Les zones de plusieurs lignes (`textarea`) n'en ont pas besoin : Chromium ne garde que les
// `input`. Et sur Android, l'attribut couperait les suggestions de mots du clavier.

import ts from "typescript";
import { describe, expect, it } from "vitest";
import conf from "../../src-tauri/tauri.conf.json?raw";

const sources = import.meta.glob<string>(["../**/*.tsx", "!../**/*.test.tsx"], { query: "?raw", import: "default", eager: true });

/** Les `input` où l'on ne tape rien : la saisie automatique ne les concerne pas. */
const SANS_SAISIE = new Set(["checkbox", "radio", "range", "file", "button", "submit", "reset", "color", "hidden", "image"]);

/** Toutes les chaînes d'une valeur d'attribut : `"date"`, ou les deux branches d'un `? :`. */
function chaines(n: ts.Node | undefined): string[] {
  if (!n) return [];
  if (ts.isStringLiteral(n)) return [n.text];
  if (ts.isJsxExpression(n) || ts.isParenthesizedExpression(n)) return chaines(n.expression);
  if (ts.isConditionalExpression(n)) return [...chaines(n.whenTrue), ...chaines(n.whenFalse)];
  // Une valeur calculée ailleurs : inconnue, donc le champ est vérifié.
  return ["?"];
}

/** Les champs où l'on tape sans `autoComplete="off"` : « fichier:ligne ». */
function oublis(nom: string, source: string): string[] {
  const fichier = ts.createSourceFile(nom, source, ts.ScriptTarget.Latest, true, ts.ScriptKind.TSX);
  const trouves: string[] = [];
  const visiter = (n: ts.Node) => {
    if ((ts.isJsxSelfClosingElement(n) || ts.isJsxOpeningElement(n)) && n.tagName.getText(fichier) === "input") {
      const valeur = (attribut: string) =>
        chaines(
          n.attributes.properties.filter(ts.isJsxAttribute).find((a) => a.name.getText(fichier) === attribut)?.initializer,
        );
      const types = valeur("type");
      const tape = types.length === 0 || !types.every((t) => SANS_SAISIE.has(t));
      if (tape && valeur("autoComplete").join() !== "off")
        trouves.push(`${nom.replace(/^\.\.\//, "src/")}:${fichier.getLineAndCharacterOfPosition(n.getStart(fichier)).line + 1}`);
    }
    ts.forEachChild(n, visiter);
  };
  visiter(fichier);
  return trouves;
}

describe("rien de tapé ne reste dans la WebView (#1129)", () => {
  it("la fenêtre coupe la saisie automatique de WebView2", () => {
    const { windows } = JSON.parse(conf).app as { windows: { label: string; generalAutofillEnabled?: boolean }[] };
    expect(windows.length).toBeGreaterThan(0);
    expect(windows.filter((w) => w.generalAutofillEnabled !== false).map((w) => w.label)).toEqual([]);
  });

  it("repère un champ sans l'attribut, pas une case ni un curseur", () => {
    expect(oublis("a.tsx", "const a = <input value={v} />;")).toEqual(["a.tsx:1"]);
    expect(oublis("a.tsx", 'const a = <input type="search" />;')).toHaveLength(1);
    expect(oublis("a.tsx", 'const a = <input autoComplete="on" />;')).toHaveLength(1);
    expect(oublis("a.tsx", "const a = <input type={genre} />;")).toHaveLength(1);
    expect(oublis("a.tsx", 'const a = <input type={x ? "checkbox" : "text"} />;')).toHaveLength(1);
    expect(oublis("a.tsx", 'const a = <input type="search" autoComplete="off" />;')).toEqual([]);
    expect(oublis("a.tsx", 'const a = <input type={x ? "checkbox" : "radio"} />;')).toEqual([]);
    expect(oublis("a.tsx", 'const a = <input type="range" />;')).toEqual([]);
  });

  it("chaque champ où l'on tape porte autoComplete=\"off\"", () => {
    expect(Object.keys(sources)).toContain("../components/RightPanel.tsx");
    const tous = Object.entries(sources).flatMap(([nom, source]) => oublis(nom, source));
    expect(tous, 'ajouter autoComplete="off" : WebView2 garderait ce qui y est tapé').toEqual([]);
  });
});
