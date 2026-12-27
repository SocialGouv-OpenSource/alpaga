// Étiquettes de champs (#1471, RGAA 11.1, test 11.1.3) : un champ de saisie (`input`, `textarea`,
// `select`) qui a un nom pour les lecteurs d’écran — `aria-label`, `aria-labelledby`, ou une
// étiquette `<label>`, même masquée (`sr-only`) — doit aussi montrer ce nom à l’écran : une
// étiquette visible, ou une infobulle `title` qui la reprend, comme la zone de saisie depuis
// #196. Sans cela, la seule indication à l’écran est le texte d’exemple (placeholder), qui
// s’efface à la première lettre frappée.
//
// Les cases à cocher, les boutons radio et les champs fichiers sont hors champ : le ticket vise
// les champs de saisie, et leur étiquette est écrite à côté d’eux. Un champ sans nom du tout
// est une autre règle (RGAA 11.1.1) : il ne passe pas par cet essai.
//
// L’essai lit le JSX des composants (fichiers .tsx de src/), sans les essais, comme
// `erreurs-annoncees.test.ts`. Une étiquette n’est vue comme visible que si l’essai sait la
// lire : un `<label>` associé (`htmlFor`) ou enveloppant, non masqué, avec du contenu ; ou un
// `aria-labelledby` qui vise, dans le même fichier, un élément visible. Le reste passe par la
// liste des exceptions, chacune avec sa raison.

import ts from "typescript";
import { describe, expect, it } from "vitest";

const sources = import.meta.glob<string>(["../**/*.tsx", "!../**/*.test.tsx"], {
  query: "?raw",
  import: "default",
  eager: true,
});

/** La valeur d’un attribut JSX : un littéral sans guillemets, ou le texte de son expression. */
function valeur(attributs: ts.JsxAttributes, nom: string): string | null {
  for (const a of attributs.properties) {
    if (!ts.isJsxAttribute(a) || a.name.getText() !== nom) continue;
    const init = a.initializer;
    if (!init) return "";
    if (ts.isStringLiteral(init)) return init.text;
    if (ts.isJsxExpression(init)) return init.expression ? init.expression.getText() : "";
    return init.getText();
  }
  return null;
}

const ouvrant = (n: ts.Node) => (ts.isJsxElement(n) ? n.openingElement : ts.isJsxSelfClosingElement(n) ? n : null);

const baliseDe = (o: ts.JsxOpeningElement | ts.JsxSelfClosingElement, fichier: ts.SourceFile) =>
  o.tagName.getText(fichier).toLowerCase();

/** Cet élément porte `sr-only` (la seule classe du dépôt qui masque à l’écran sans retirer le
 * nom aux lecteurs d’écran), ou `aria-hidden="true"`, ou `hidden`. */
function masque(o: ts.JsxOpeningElement | ts.JsxSelfClosingElement): boolean {
  const classe = valeur(o.attributes, "className");
  if (classe !== null && /(^|\s)sr-only($|\s)/.test(classe)) return true;
  if (valeur(o.attributes, "aria-hidden") === "true") return true;
  return valeur(o.attributes, "hidden") !== null;
}

/** Cet élément JSX montre quelque chose : du texte, un littéral, ou une expression à juger plus
 * tard. Les attributs (le texte d’exemple d’un champ, par exemple) ne comptent pas, et le
 * contenu d’un champ non plus : un placeholder n’est pas une étiquette. */
function aDuContenu(element: ts.JsxElement): boolean {
  let contenu = false;
  const visiter = (n: ts.Node) => {
    if ((ts.isJsxText(n) || ts.isStringLiteral(n) || ts.isNoSubstitutionTemplateLiteral(n)) && /\S/.test(n.text)) {
      contenu = true;
    } else if (ts.isJsxExpression(n) && n.expression) {
      contenu = true;
    } else if (ts.isJsxElement(n) || ts.isJsxFragment(n)) {
      ts.forEachChild(n, visiter);
    }
    // Ni l’élément ouvrant (ses attributs ne sont pas du contenu) ni un champ seul.
  };
  ts.forEachChild(element, visiter);
  return contenu;
}

/** Une étiquette `<label>` entière : visible quand elle n’est pas masquée et montre du contenu. */
const etiqueteVisible = (o: ts.JsxOpeningElement | ts.JsxSelfClosingElement, element: ts.JsxElement) =>
  !masque(o) && aDuContenu(element);

/** Les champs exemptés, chacun avec sa raison : leur nom se voit d’une autre façon, ou
 * l’infobulle ne s’applique pas. Le fichier porte sur src/. */
const EXCEPTIONS: { fichier: string; balise: string; avecLabelAria?: string; raison: string }[] = [
  {
    fichier: "Search.tsx",
    balise: "select",
    avecLabelAria: "name",
    // Les filtres de la recherche et de Mentions : le select natif est invisible, posé sous la
    // puce, qui écrit son nom à l’écran (« Dans : … », « De : … », « Date : … »). Une infobulle
    // ne se survole pas sur un champ invisible : le nom visible est celui de la puce.
    raison: "le nom est écrit sur la puce",
  },
];

/** Les champs (input, textarea, select) nommés mais sans étiquette visible ni title, en
 * « fichier:ligne ». */
function muets(nom: string, code: string): string[] {
  const fichier = ts.createSourceFile(nom, code, ts.ScriptTarget.Latest, true, ts.ScriptKind.TSX);
  const relatif = nom.replace(/^\.\.\//, "");
  const refus: string[] = [];

  // Les étiquettes associées par `htmlFor`, et les éléments visés par un `aria-labelledby`,
  // vus d’abord : une seule passe ne suppose pas qu’elles précèdent les champs.
  const associees = new Map<string, boolean>();
  const visees = new Map<string, boolean>();
  const voirEtiquettes = (n: ts.Node) => {
    const o = ouvrant(n);
    if (o && ts.isJsxElement(n)) {
      const hfor = valeur(o.attributes, "htmlFor");
      if (hfor !== null) associees.set(hfor, etiqueteVisible(o, n));
      const id = valeur(o.attributes, "id");
      if (id !== null) visees.set(id, etiqueteVisible(o, n));
    }
    ts.forEachChild(n, voirEtiquettes);
  };
  voirEtiquettes(fichier);

  const visiter = (n: ts.Node, ancetres: boolean[]) => {
    const o = ouvrant(n);
    if (!o) {
      ts.forEachChild(n, (c) => visiter(c, ancetres));
      return;
    }
    const balise = baliseDe(o, fichier);
    // Une étiquette qui enveloppe ses enfants, visible ou non : les deux comptent, l’une pour
    // le nom, l’autre pour ce qui se voit.
    const enveloppe = balise === "label" && ts.isJsxElement(n) ? etiqueteVisible(o, n) : null;
    const descendre = enveloppe === null ? ancetres : [...ancetres, enveloppe];
    if (balise === "input" || balise === "textarea" || balise === "select") {
      const type = valeur(o.attributes, "type");
      const horsChamp = ["checkbox", "radio", "hidden", "button", "submit", "reset", "image", "file"].includes(type ?? "");
      if (!horsChamp) {
        const nomAria = valeur(o.attributes, "aria-label");
        const nomPar = valeur(o.attributes, "aria-labelledby");
        const id = valeur(o.attributes, "id");
        const title = valeur(o.attributes, "title");
        // Le nom accessible : aria-label, aria-labelledby, l’étiquette associée par l’id, ou
        // l’étiquette qui enveloppe le champ.
        const nomme =
          (nomAria !== null && nomAria !== "") ||
          (nomPar !== null && nomPar !== "") ||
          (id !== null && associees.has(id)) ||
          ancetres.length > 0;
        // Ce qui se voit : une étiquette associée ou enveloppante qui se voit, ou un
        // `aria-labelledby` qui vise, dans ce fichier, un élément qui se voit.
        const vues =
          nomPar === null
            ? []
            : nomPar
                .split(/\s+/)
                .map((ref) => visees.get(ref))
                .filter((v) => v !== undefined);
        const visible = ancetres.some(Boolean) || (id !== null && associees.get(id) === true) || vues.some(Boolean);
        const exception = EXCEPTIONS.find(
          (e) =>
            relatif.endsWith(e.fichier) &&
            balise === e.balise &&
            (e.avecLabelAria === undefined || nomAria === e.avecLabelAria),
        );
        if (nomme && !visible && (title === null || title === "") && !exception) {
          const { line } = fichier.getLineAndCharacterOfPosition(o.getStart(fichier));
          refus.push(`${relatif}:${line + 1}`);
        }
      }
    }
    ts.forEachChild(n, (c) => visiter(c, descendre));
  };
  visiter(fichier, []);
  return refus;
}

describe("étiquettes de champs (#1471)", () => {
  it("les fichiers lus sont bien les composants", () => {
    expect(Object.keys(sources)).toContain("../components/Dialogs.tsx");
    expect(Object.keys(sources)).toContain("../components/RightPanel.tsx");
    expect(Object.keys(sources)).toContain("../components/EmojiPicker.tsx");
    expect(Object.keys(sources)).toContain("../components/Search.tsx");
  });

  it("repère un champ nommé sans étiquette visible ni title", () => {
    // Le nom vient de l’attribut seul : refusé sans title.
    expect(muets("x.tsx", 'const a = <input aria-label="Filtre" placeholder="Filtre" />;')).toEqual(["x.tsx:1"]);
    // Une étiquette masquée (sr-only) ne se voit pas : refusé sans title.
    expect(muets("x.tsx", 'const a = <><label htmlFor="c" className="sr-only">Filtre</label><input id="c" /></>;')).toEqual([
      "x.tsx:1",
    ]);
    // Un title non vide suffit, comme une étiquette qui se voit.
    expect(muets("x.tsx", 'const a = <input aria-label="Filtre" title="Filtre" placeholder="Filtre" />;')).toEqual([]);
    expect(muets("x.tsx", 'const a = <input aria-label="Filtre" title="" placeholder="Filtre" />;')).toEqual(["x.tsx:1"]);
    expect(muets("x.tsx", 'const a = <><label htmlFor="c">Filtre</label><input id="c" placeholder="Filtre" /></>;')).toEqual([]);
    // L’étiquette qui enveloppe le champ se voit aussi (curseur « Zoom », case d’un sondage).
    expect(muets("x.tsx", 'const a = <label><span>Zoom</span><input type="range" /></label>;')).toEqual([]);
    // Une étiquette qui enveloppe mais est masquée donne un nom, qui ne se voit pas.
    expect(muets("x.tsx", 'const a = <label className="sr-only">Filtre<input /></label>;')).toEqual(["x.tsx:1"]);
    expect(muets("x.tsx", 'const a = <label aria-hidden="true">Filtre<input /></label>;')).toEqual(["x.tsx:1"]);
    // `aria-labelledby` qui vise un texte visible du même fichier.
    expect(muets("x.tsx", 'const a = <><span id="e">Filtre</span><input aria-labelledby="e" placeholder="Filtre" /></>;')).toEqual([]);
    expect(muets("x.tsx", 'const a = <><span id="e" className="sr-only">Filtre</span><input aria-labelledby="e" /></>;')).toEqual([
      "x.tsx:1",
    ]);
    // Les cases, boutons radio et champs fichiers sont hors champ ; un champ sans nom du tout aussi.
    expect(muets("x.tsx", 'const a = <input type="checkbox" />;')).toEqual([]);
    expect(muets("x.tsx", 'const a = <input type="file" />;')).toEqual([]);
    expect(muets("x.tsx", 'const a = <input placeholder="Sans nom" />;')).toEqual([]);
  });

  it("tout champ nommé porte une étiquette visible ou un title (RGAA 11.1.3)", () => {
    const tous = Object.entries(sources).flatMap(([nom, code]) => muets(nom, code));
    expect(tous, "ajouter un title qui reprend le nom, ou rendre l’étiquette visible").toEqual([]);
  });

  it("le select des filtres en puce est exempté, et lui seul", () => {
    // Le nom du select de `ChipSelect` est écrit sur la puce, à côté.
    expect(muets("Search.tsx", "const a = <select aria-label={name} />;")).toEqual([]);
    // Un autre nom, ou un autre fichier, reste soumis à la règle.
    expect(muets("Search.tsx", 'const a = <select aria-label="Trier" />;')).toEqual(["Search.tsx:1"]);
    expect(muets("Autre.tsx", "const a = <select aria-label={name} />;")).toEqual(["Autre.tsx:1"]);
  });
});
