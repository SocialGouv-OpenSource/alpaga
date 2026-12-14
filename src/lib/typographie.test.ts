// Typographie des textes d’Alpaga (#211) : une espace insécable (U+00A0) après « et
// avant », et devant : ; ? !. Avec une espace ordinaire, le navigateur peut couper la
// ligne entre le guillemet ou le signe et le mot, et laisser un « seul en fin de ligne.
//
// L’essai lit les fichiers de src/ et n’en garde que les textes : chaînes, gabarits et
// textes JSX, sans les commentaires. Les messages de la démo imitent ceux des
// utilisateurs, auxquels Alpaga ne touche pas : demo.ts n’est pas vérifié.

import ts from "typescript";
import { describe, expect, it } from "vitest";

const sources = import.meta.glob<string>(["../**/*.{ts,tsx}", "!../**/*.test.{ts,tsx}", "!../**/*.d.ts", "!./demo.ts"], {
  query: "?raw",
  import: "default",
  eager: true,
});

/** Une espace ordinaire (ou un retour à la ligne) là où il faut une insécable. */
const FAUTE = /«[ \t\r\n]|[ \t\r\n]»|[ \t\r\n][:;?!](?![\p{L}\p{N}])/u;

/** Les textes fautifs d’un fichier : « ligne : texte ». */
function fautes(nom: string, source: string): string[] {
  const fichier = ts.createSourceFile(nom, source, ts.ScriptTarget.Latest, true, nom.endsWith("x") ? ts.ScriptKind.TSX : ts.ScriptKind.TS);
  const trouvees: string[] = [];
  const visiter = (n: ts.Node) => {
    let texte: string | null = null;
    if (ts.isJsxText(n)) texte = n.getFullText(fichier);
    else if (
      ts.isStringLiteral(n) ||
      ts.isNoSubstitutionTemplateLiteral(n) ||
      ts.isTemplateHead(n) ||
      ts.isTemplateMiddle(n) ||
      ts.isTemplateTail(n)
    )
      texte = n.getText(fichier);
    if (texte !== null && FAUTE.test(texte)) {
      const ligne = fichier.getLineAndCharacterOfPosition(n.getStart(fichier)).line + 1;
      trouvees.push(`${nom.replace(/^\.\.\//, "src/")}:${ligne} : ${texte.trim().slice(0, 80)}`);
    }
    ts.forEachChild(n, visiter);
  };
  visiter(fichier);
  return trouvees;
}

describe("typographie (#211)", () => {
  it("lit bien les fichiers de l’interface", () => {
    expect(Object.keys(sources)).toContain("../components/Dialogs.tsx");
    expect(Object.keys(sources).length).toBeGreaterThan(30);
  });

  it("repère une espace ordinaire, pas une insécable ni un commentaire", () => {
    expect(fautes("a.ts", 'const a = "Supprimer ?";')).toHaveLength(1);
    expect(fautes("a.tsx", "const a = <p>Visible dans « Parcourir »</p>;")).toHaveLength(1);
    expect(fautes("a.tsx", "const a = <p>{nom} : texte</p>;")).toHaveLength(1);
    expect(fautes("a.ts", "const a = `${nom} : texte`;")).toHaveLength(1);
    expect(fautes("a.ts", 'const a = "Supprimer\u00a0?"; // « commentaire »')).toEqual([]);
    expect(fautes("a.ts", 'const a = "08:30 https://exemple.fr/?q=1";')).toEqual([]);
  });

  it("textes de l’interface : insécables dans les guillemets et devant : ; ? !", () => {
    const toutes = Object.entries(sources).flatMap(([nom, source]) => fautes(nom, source));
    expect(toutes, "remplacer l’espace par une insécable, U+00A0").toEqual([]);
  });
});
