// Temps de calcul borné (#1336) : les fonctions qui lisent un texte reçu répondent vite, même
// quand il est long, et rendent ce qu'elles ont toujours rendu.

import { describe, expect, it } from "vitest";
import { plainPreview, quotePreview, trimEndOf, withoutOrganisation } from "./format";
import { firstLink } from "./links";
import {
  ATX,
  codeText,
  DELIMITER_ROW,
  FENCE,
  headingText,
  ITEM,
  linkTarget,
  parseMarkdown,
  type RichNode,
} from "./markdown";
import { mentionLabel } from "./mentions";
import { suiteLink } from "./suite";

/** Temps du processeur (Node), en µs, compté depuis une première lecture. */
declare const process: { cpuUsage(depuis?: Temps): Temps };
type Temps = { user: number; system: number };

/** Longueur des textes : bien au-delà d'un message ordinaire. */
const LONG = 50_000;
/**
 * Temps du processeur permis pour toute une famille de textes, en ms. Une lecture proportionnelle
 * à la longueur en prend cent fois moins : une machine lente ou chargée ne change pas le résultat.
 */
const BORNE = 10_000;

const DEBUTS = ["", " ", "a", "# ", "- ", "- |", "```", "~~~", "[a](", "/", "```a", "x ["];
const MOTIFS = [
  ...[" ", "\t", "\n", "a", "#", "-", "~", "`", "|", "[", "]", "(", ")", ".", "/", "*", '"'],
  ...["[a](", " a", "- ", "-|"],
];
const FINS = ["", "x", " ", "`", "]", ")", " x y", "\u2028"];

/** Un début, un motif répété, une fin : toutes les combinaisons, de `longueur` caractères environ. */
function* textes(longueur: number): Generator<string> {
  for (const debut of DEBUTS)
    for (const motif of MOTIFS)
      for (const fin of FINS) yield debut + motif.repeat(Math.floor(longueur / motif.length)) + fin;
}

describe("temps de calcul borné", () => {
  it.each<[string, (texte: string) => unknown]>([
    ["bloc de code", (t) => FENCE.exec(t)],
    ["titre", (t) => headingText(ATX.exec(t)?.[2] ?? t)],
    ["élément de liste", (t) => ITEM.exec(t)],
    ["séparateur de tableau", (t) => DELIMITER_ROW.exec(t)],
    ["adresse d'un lien", linkTarget],
    ["code en ligne", codeText],
    ["aperçu", plainPreview],
    ["aperçu d'un rappel", quotePreview],
    ["nom sans organisation", withoutOrganisation],
    ["nom d'une mention", mentionLabel],
    ["premier lien", (t) => firstLink(`https://exemple.fr/${t}`)],
    ["premier lien, derrière un texte", (t) => firstLink(t)],
    ["lien d'un service", (t) => suiteLink(`https://docs.numerique.gouv.fr/${t}`)],
    ["fin de phrase", (t) => trimEndOf(t, /[.\s]/)],
  ])(
    "%s",
    (_, lecture) => {
      const debut = process.cpuUsage();
      let ms = 0;
      for (const texte of textes(LONG)) {
        lecture(texte);
        const { user, system } = process.cpuUsage(debut);
        ms = (user + system) / 1000;
        if (ms > BORNE) break;
      }
      expect(ms).toBeLessThan(BORNE);
    },
    120_000,
  );
});

describe("le rendu ne change pas", () => {
  /** L'arbre en une ligne : `balise(contenu)`. */
  const arbre = (nodes: RichNode[]): string =>
    nodes
      .map((n) =>
        typeof n === "string" ? n : `${n.tag}${n.attrs ? JSON.stringify(n.attrs) : ""}(${arbre(n.children)})`,
      )
      .join("");

  it.each([
    ["# Titre", "h1(Titre)"],
    ["##  Titre ##  ", "h2(Titre)"],
    ["# a # #", "h1(a #)"],
    ["# C#", "h1(C#)"],
    ["# #", "h1(#)"],
    ["#", "h1()"],
    ["#titre", "p(#titre)"],
    ["####### sept", "p(####### sept)"],
    ["```js  suite\nx\n```", 'pre(code{"lang":"js"}(x))'],
    ["~~~~\nx\n~~~\n~~~~", "pre(code(x\n~~~))"],
    ["``` a`b", "p(``` a`b)"],
    ["-   a", "ul(li(a))"],
    ["a|b\n-|:-:\n1|2", 'table(thead(tr(th(a)th{"align":"center"}(b)))tbody(tr(td(1)td{"align":"center"}(2))))'],
    ["a|b\n|-|-|  ", "table(thead(tr(th(a)th(b))))"],
    ["a|b\n-|-||", "p(a|bbr()-|-||)"],
    ['[x](https://exemple.fr "un titre")', 'p(a{"href":"https://exemple.fr"}(x))'],
    ["[x]( <https://exemple.fr> )", 'p(a{"href":"https://exemple.fr"}(x))'],
    ['[x]( "un titre")', "p(x)"],
    ["[x](un deux)", "p([x](un deux))"],
    ["`` ` ``", "p(code(`))"],
    ["`  a `", "p(code( a))"],
    ["`  `", "p(code(  ))"],
  ])("markdown : %j", (texte, attendu) => {
    expect(arbre(parseMarkdown(texte))).toBe(attendu);
  });

  it.each([
    ["- un\n- deux", "• un\n• deux"],
    ["avant\n\n\n  * un", "avant\n• un"],
    ["  - un", "• un"],
    ["- \n- un", "• • un"],
    ["- \n - un", "• - un"],
    ["un - deux", "un - deux"],
    ["un - \n- deux", "un - \n• deux"],
    ["-un", "-un"],
    ["un\n-", "un\n-"],
  ])("puces d'un aperçu : %j", (texte, attendu) => {
    expect(plainPreview(texte)).toBe(attendu);
  });

  it.each([
    ["voir [le guide](https://exemple.fr) et [la suite](b)", "voir le guide et la suite"],
    ["[a [b](c)", "a [b"],
    ["[](c) [d](e)", "[](c) d"],
    ["[a] [b](c)", "[a] b"],
    ["[a](b c) [d](e)", "[a](b c) d"],
    ["[a]() [b](c]d)", "[a]() b"],
    ["[a](b", "[a](b"],
  ])("liens d'un aperçu : %j", (texte, attendu) => {
    expect(quotePreview(texte)).toBe(attendu);
  });

  it.each([
    ["Marie Dupont [DNUM]", "Marie Dupont"],
    ["Marie [a] [DNUM] ", "Marie [a]"],
    ["Marie [a [b]", "Marie"],
    ["Marie b]", "Marie b]"],
    ["[DNUM]", ""],
    ["Marie", "Marie"],
  ])("nom sans organisation : %j", (nom, attendu) => {
    expect(withoutOrganisation(nom)).toBe(attendu);
  });

  it("fin d'une adresse, d'un chemin et d'une phrase", () => {
    expect(firstLink("(voir https://exemple.fr/a_(b)).")).toBe("https://exemple.fr/a_(b");
    expect(firstLink("https://exemple.fr/a?!")).toBe("https://exemple.fr/a");
    expect(suiteLink("https://docs.numerique.gouv.fr///")).toBeNull();
    expect(trimEndOf("Refonte du site. . ", /[.\s]/)).toBe("Refonte du site");
    expect(trimEndOf("...", /[.\s]/)).toBe("");
  });
});
