// Erreurs annoncées (#1027, RGAA 7.5) : une ligne d'erreur (`row-error`, ou `m-sheet-error` au
// téléphone) qui apparaît doit être dite par un lecteur d'écran. Elle porte `role="alert"`, ou se
// trouve dans une zone déjà annoncée (`role="alert"`, `role="status"`, `aria-live` autre que
// « off »). Sans cela, une personne qui ne voit pas l'écran ne sait pas que son action a échoué.
// Une classe calculée (ternaire, gabarit) se juge sur le texte de son expression ; une classe
// rangée dans une variable n'est pas vue. Une zone cachée (`aria-hidden`, `hidden`) ou coupée
// (`aria-live="off"`) n'annonce rien, quel que soit son rôle.
//
// Une phrase « Impossible de… » est une erreur, quelle que soit sa classe (#1031) : le
// chargement d'un canal ou d'un fil n'a pas `row-error`.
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
    if (!ts.isJsxAttribute(a) || a.name.getText() !== nom) continue;
    // Un attribut sans valeur (`hidden`) est présent : vrai.
    const init = a.initializer;
    if (!init) return "true";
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

/** Les classes des lignes d'erreur. */
const ERREURS = ["row-error", "m-sheet-error"];

/** Le texte de `className` : sa valeur littérale, ou le source de l'expression qui la calcule. */
function classes(attributs: ts.JsxAttributes, fichier: ts.SourceFile): string | null {
  for (const a of attributs.properties) {
    if (!ts.isJsxAttribute(a) || a.name.getText(fichier) !== "className" || !a.initializer) continue;
    return ts.isStringLiteral(a.initializer) ? a.initializer.text : a.initializer.getText(fichier);
  }
  return null;
}

/** Un texte affiché qui dit un échec : du JSX, une chaîne ou un gabarit « Impossible de… ». */
const ditUnEchec = (n: ts.Node) =>
  (ts.isJsxText(n) || ts.isStringLiteral(n) || ts.isNoSubstitutionTemplateLiteral(n) || ts.isTemplateHead(n)) &&
  n.text.trimStart().startsWith("Impossible de ");

/** Ce texte est dans l'arbre JSX, pas dans un attribut ni dans du code à part. */
const affiche = (n: ts.Node): boolean =>
  !!n.parent && !ts.isJsxAttribute(n.parent) && (ts.isJsxElement(n.parent) || affiche(n.parent));

const ouvrant = (n: ts.Node) => (ts.isJsxElement(n) ? n.openingElement : ts.isJsxSelfClosingElement(n) ? n : null);

/** Cet élément, ou un de ses ancêtres, est une zone que les lecteurs d'écran annoncent. */
function annonce(n: ts.Node): boolean {
  for (let p: ts.Node | undefined = n; p; p = p.parent) {
    const o = ouvrant(p);
    if (!o) continue;
    const role = valeur(o.attributes, "role");
    const live = valeur(o.attributes, "aria-live");
    if (valeur(o.attributes, "aria-hidden") === "true" || valeur(o.attributes, "hidden") !== null || live === "off") {
      return false;
    }
    if (role === "alert" || role === "status" || live === "polite" || live === "assertive") return true;
  }
  return false;
}

/** Les lignes d'erreur muettes d'un fichier : « fichier:ligne ». */
function muettes(nom: string, source: string): string[] {
  const fichier = ts.createSourceFile(nom, source, ts.ScriptTarget.Latest, true, ts.ScriptKind.TSX);
  const trouvees: string[] = [];
  const visiter = (n: ts.Node) => {
    const o = ouvrant(n);
    const classe = o ? classes(o.attributes, fichier) : null;
    const erreur = classe !== null && ERREURS.some((c) => new RegExp(`(^|[^\\w-])${c}($|[^\\w-])`).test(classe));
    if ((erreur || (ditUnEchec(n) && affiche(n))) && !annonce(n)) {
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

  it("une phrase « Impossible de… » muette est vue, quelle que soit sa classe (#1031)", () => {
    expect(muettes("x.tsx", 'const a = <p className="empty">Impossible de charger le fil : {e}</p>;')).toEqual(["x.tsx:1"]);
    expect(muettes("x.tsx", 'const a = <p className="empty" role="alert">Impossible de charger le fil : {e}</p>;')).toEqual([]);
    expect(muettes("x.tsx", 'const a = <div>{e ? `Impossible de charger ce canal : ${e}` : "Chargement…"}</div>;')).toEqual(["x.tsx:1"]);
    expect(muettes("x.tsx", 'const a = <div role="alert">{e && "Impossible de charger ce canal."}</div>;')).toEqual([]);
    // Une infobulle ou un message passé à une fonction n'est pas une ligne affichée.
    expect(muettes("x.tsx", 'const a = <p title="Impossible de charger">x</p>; notify("Impossible de copier.");')).toEqual([]);
  });

  it("l'essai voit une ligne muette, et accepte une zone annoncée", () => {
    expect(muettes("x.tsx", 'const a = <p className="row-error">{e}</p>;')).toEqual(["x.tsx:1"]);
    expect(muettes("x.tsx", 'const a = <p className="row-error" role="alert">{e}</p>;')).toEqual([]);
    expect(muettes("x.tsx", 'const a = <div role="status"><span className="row-error">{e}</span></div>;')).toEqual([]);
    expect(muettes("x.tsx", 'const a = <div aria-live="polite"><p className={"row-error big"}>{e}</p></div>;')).toEqual([]);
    expect(muettes("x.tsx", "const a = <p className={`row-error ${x}`}>{e}</p>;")).toEqual(["x.tsx:1"]);
    // Une classe calculée, une zone « off » et la ligne d'erreur du téléphone (#1027).
    expect(muettes("x.tsx", 'const a = <p className={e ? "row-error" : "field-hint"}>{e}</p>;')).toEqual(["x.tsx:1"]);
    expect(muettes("x.tsx", "const a = <p className={`${x} row-error`}>{e}</p>;")).toEqual(["x.tsx:1"]);
    expect(muettes("x.tsx", 'const a = <p className={["row-error"].join(" ")}>{e}</p>;')).toEqual(["x.tsx:1"]);
    expect(muettes("x.tsx", 'const a = <div aria-live="off"><p className="row-error">{e}</p></div>;')).toEqual(["x.tsx:1"]);
    expect(muettes("x.tsx", 'const a = <p className="m-sheet-error">{e}</p>;')).toEqual(["x.tsx:1"]);
    expect(muettes("x.tsx", 'const a = <p className="row-errors">{e}</p>;')).toEqual([]);
    // Une zone dont l'annonce n'est pas sûre, ou coupée, ou cachée.
    expect(muettes("x.tsx", 'const a = <div aria-live={x}><p className="row-error">{e}</p></div>;')).toEqual(["x.tsx:1"]);
    expect(muettes("x.tsx", 'const a = <div role="status" aria-live="off"><p className="row-error">{e}</p></div>;')).toEqual(["x.tsx:1"]);
    expect(muettes("x.tsx", 'const a = <div aria-live="polite" aria-hidden="true"><p className="row-error">{e}</p></div>;')).toEqual(["x.tsx:1"]);
    expect(muettes("x.tsx", 'const a = <div role="alert" hidden><p className="row-error">{e}</p></div>;')).toEqual(["x.tsx:1"]);
  });
});
