// « Chargement de vos salons… » annoncé (#1474, RGAA 7.5) : au lancement, la phrase s’affiche
// au bureau (`Main`, `.invite`) et au téléphone (`Home`, `.m-empty`) tant que la liste des
// salons n’est pas arrivée. Comme pour les « Aucun résultat » des fenêtres (#1462), une région
// `status` montée en même temps que son texte n’est pas toujours lue : la phrase est dite par la
// région de l’app, déjà en place (`announce` du store), et l’élément visible n’est pas lui-même
// une région `status`, pour ne pas risquer de la dire deux fois. La démo charge ses salons tout
// de suite et ne montre jamais cet écran : l’essai lit le JSX des deux composants, comme
// `erreurs-annoncees.test.ts`.

import ts from "typescript";
import { describe, expect, it } from "vitest";

const sources = import.meta.glob<string>(["../components/Main.tsx", "../mobile/Home.tsx"], {
  query: "?raw",
  import: "default",
  eager: true,
});

/** La phrase d’attente du lancement. */
const PHRASE = "Chargement de vos salons…";

/** La valeur d’un attribut JSX écrit en chaîne, ou null s’il est absent ou calculé. */
function valeur(attributs: ts.JsxAttributes, nom: string): string | null {
  for (const a of attributs.properties) {
    if (!ts.isJsxAttribute(a) || a.name.getText() !== nom) continue;
    const init = a.initializer;
    return init && ts.isStringLiteral(init) ? init.text : null;
  }
  return null;
}

const ouvrant = (n: ts.Node) => (ts.isJsxElement(n) ? n.openingElement : ts.isJsxSelfClosingElement(n) ? n : null);

/** Ce texte, ou un de ses ancêtres JSX, porte `role="status"`. */
function dansStatus(n: ts.Node): boolean {
  for (let p: ts.Node | undefined = n; p; p = p.parent) {
    const o = ouvrant(p);
    if (o && valeur(o.attributes, "role") === "status") return true;
  }
  return false;
}

/** La fonction qui englobe ce nœud, ou null. */
function englobant(n: ts.Node): ts.FunctionLikeDeclaration | null {
  for (let p = n.parent; p; p = p.parent) {
    if (
      ts.isFunctionDeclaration(p) ||
      ts.isArrowFunction(p) ||
      ts.isFunctionExpression(p) ||
      ts.isMethodDeclaration(p)
    )
      return p;
  }
  return null;
}

/** Ce nœud contient un appel `announce("…")` avec la phrase exacte. */
function ditAnnounce(n: ts.Node, phrase: string): boolean {
  if (ts.isCallExpression(n) && ts.isIdentifier(n.expression) && n.expression.text === "announce") {
    const arg = n.arguments[0];
    if (n.arguments.length === 1 && ts.isStringLiteral(arg) && arg.text === phrase) return true;
  }
  return ts.forEachChild(n, (c) => ditAnnounce(c, phrase)) === true;
}

/** Ce que le fichier fait de la phrase : affichée dans une région `status` à elle seule, dite par `announce`. */
function affichages(nom: string, source: string): { status: boolean; dite: boolean }[] {
  const fichier = ts.createSourceFile(nom, source, ts.ScriptTarget.Latest, true, ts.ScriptKind.TSX);
  const trouvees: { status: boolean; dite: boolean }[] = [];
  const visiter = (n: ts.Node) => {
    if (ts.isJsxText(n) && n.text.trim() === PHRASE) {
      const f = englobant(n);
      trouvees.push({ status: dansStatus(n), dite: f !== null && ditAnnounce(f, PHRASE) });
    }
    ts.forEachChild(n, visiter);
  };
  visiter(fichier);
  return trouvees;
}

describe("« Chargement de vos salons… » annoncé (#1474, RGAA 7.5)", () => {
  it("les deux écrans du lancement sont lus", () => {
    expect(Object.keys(sources).sort()).toEqual(["../components/Main.tsx", "../mobile/Home.tsx"]);
  });

  it("la phrase s’affiche une fois par écran, au bureau comme au téléphone", () => {
    for (const [nom, source] of Object.entries(sources)) {
      expect(affichages(nom, source).length, `la phrase doit s’afficher une fois dans ${nom}`).toBe(1);
    }
  });

  it("l’élément visible n’est pas une région status : montée avec son texte, elle serait mal lue, ou deux fois", () => {
    for (const [nom, source] of Object.entries(sources)) {
      expect(
        affichages(nom, source)[0]?.status,
        `retirer role="status" de la phrase dans ${nom} : c’est la région de l’app qui la dit`,
      ).toBe(false);
    }
  });

  it("la phrase est dite par la région de l’app, déjà en place (#1462)", () => {
    for (const [nom, source] of Object.entries(sources)) {
      const vues = affichages(nom, source);
      expect(
        vues[0]?.dite,
        `appeler announce(PHRASE) là où la phrase s’affiche, dans ${nom} : une région montée
avec son texte n’est pas toujours lue`,
      ).toBe(true);
    }
  });
});
