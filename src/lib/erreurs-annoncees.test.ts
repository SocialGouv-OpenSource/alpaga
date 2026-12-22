// Erreurs annoncées (#1027, RGAA 7.5) : une ligne d'erreur (`row-error`) qui apparaît doit être
// dite par un lecteur d'écran. Elle porte `role="alert"`, ou se trouve dans une zone déjà
// annoncée (`role="alert"`, `role="status"` ou `aria-live`). Sans cela, une personne qui ne voit
// pas l'écran ne sait pas que son action a échoué.
//
// L'essai lit le JSX des composants (fichiers .tsx de src/), sans les essais.

import ts from "typescript";
import { describe, expect, it } from "vitest";

const sources = import.meta.glob<string>(["../**/*.tsx", "!../**/*.test.tsx"], {
  query: "?raw",
  import: "default",
  eager: true,
});

/** La valeur d'un attribut JSX écrit en chaîne, ou en gabarit sans substitution. */
function valeur(attributs: ts.JsxAttributes, nom: string): string | null {
  for (const a of attributs.properties) {
    if (!ts.isJsxAttribute(a) || a.name.getText() !== nom || !a.initializer) continue;
    const init = a.initializer;
    if (ts.isStringLiteral(init)) return init.text;
    if (ts.isJsxExpression(init) && init.expression) {
      const e = init.expression;
      if (ts.isStringLiteral(e) || ts.isNoSubstitutionTemplateLiteral(e)) return e.text;
      if (ts.isTemplateExpression(e)) return e.head.text;
    }
    return "";
  }
  return null;
}

const ouvrant = (n: ts.Node) => (ts.isJsxElement(n) ? n.openingElement : ts.isJsxSelfClosingElement(n) ? n : null);

/** Cet élément, ou un de ses ancêtres, est une zone que les lecteurs d'écran annoncent. */
function annonce(n: ts.Node): boolean {
  for (let p: ts.Node | undefined = n; p; p = p.parent) {
    const o = ouvrant(p);
    if (!o) continue;
    const role = valeur(o.attributes, "role");
    if (role === "alert" || role === "status" || valeur(o.attributes, "aria-live") !== null) return true;
  }
  return false;
}

/** Les lignes d'erreur muettes d'un fichier : « fichier:ligne ». */
function muettes(nom: string, source: string): string[] {
  const fichier = ts.createSourceFile(nom, source, ts.ScriptTarget.Latest, true, ts.ScriptKind.TSX);
  const trouvees: string[] = [];
  const visiter = (n: ts.Node) => {
    const o = ouvrant(n);
    const classe = o ? valeur(o.attributes, "className") : null;
    if (classe && classe.split(/\s+/).includes("row-error") && !annonce(n)) {
      const { line } = fichier.getLineAndCharacterOfPosition(n.getStart(fichier));
      trouvees.push(`${nom.replace(/^\.\.\//, "")}:${line + 1}`);
    }
    ts.forEachChild(n, visiter);
  };
  visiter(fichier);
  return trouvees;
}

describe("erreurs annoncées (#1027)", () => {
  it("les fichiers lus sont bien les composants", () => {
    expect(Object.keys(sources)).toContain("../components/Dialogs.tsx");
  });

  it("toute ligne d'erreur est dite par un lecteur d'écran (RGAA 7.5)", () => {
    const toutes = Object.entries(sources).flatMap(([nom, source]) => muettes(nom, source));
    expect(toutes, "ajouter role=\"alert\" à la ligne d'erreur").toEqual([]);
  });

  it("l'essai voit une ligne muette, et accepte une zone annoncée", () => {
    expect(muettes("x.tsx", 'const a = <p className="row-error">{e}</p>;')).toEqual(["x.tsx:1"]);
    expect(muettes("x.tsx", 'const a = <p className="row-error" role="alert">{e}</p>;')).toEqual([]);
    expect(muettes("x.tsx", 'const a = <div role="status"><span className="row-error">{e}</span></div>;')).toEqual([]);
    expect(muettes("x.tsx", 'const a = <div aria-live="polite"><p className={"row-error big"}>{e}</p></div>;')).toEqual([]);
    expect(muettes("x.tsx", "const a = <p className={`row-error ${x}`}>{e}</p>;")).toEqual(["x.tsx:1"]);
  });
});
