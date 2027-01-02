// @vitest-environment jsdom
import { describe, expect, it } from "vitest";
import { parseHtml, parseMarkdown, type RichElement } from "./markdown";
import { richPaste } from "./richPaste";
import { isFormula, tableForClipboard } from "./tableCopy";

const copie = (markdown: string) => tableForClipboard((parseMarkdown(markdown)[0] as RichElement).children);

describe("copier un tableau reçu (#2011)", () => {
  it("le rend en HTML et en texte à tabulations", () => {
    const { html, text } = copie("| Poste | Montant |\n|---|---:|\n| **Salle** & café | 1 200,50 € |\n| vide | |");
    expect(text).toBe("Poste\tMontant\nSalle & café\t1 200,50 €\nvide\t");
    expect(html).toBe(
      "<table><tr><th>Poste</th><th>Montant</th></tr><tr><td><strong>Salle</strong> &amp; café</td><td>1 200,50 €</td></tr><tr><td>vide</td><td></td></tr></table>",
    );
  });

  it("une cellule tient sur une ligne, et un guillemet en tête n'avale pas les suivantes", () => {
    const [table] = parseHtml('<table><tr><td>un<br>deux\ttrois</td><td>"cité" ici</td><td>fin</td></tr></table>');
    const { html, text } = tableForClipboard([table]);
    expect(text).toBe('un deux trois\t"""cité"" ici"\tfin');
    expect(html).toContain("<td>un deux trois</td>");
  });

  it("collé dans Alpaga, il redevient le même tableau", () => {
    const source = "| Poste | Lien |\n| --- | --- |\n| **Salle** | [plan](https://exemple.fr/plan) |";
    const { html } = copie(source);
    expect(copie(richPaste(html)?.markdown ?? "").html).toBe(html);
  });

  it("aucune cellule ne devient une formule", () => {
    const { html, text } = copie("| a | b |\n|---|---|\n| =1+1 | **@SUM(A1)** |\n| -2+cmd | -12,5 |");
    expect(text).toBe("a\tb\n'=1+1\t'@SUM(A1)\n'-2+cmd\t-12,5");
    expect(html).toContain("<td>'=1+1</td><td>'<strong>@SUM(A1)</strong></td>");
    for (const piege of ["=1", "\u200b=1", "\u00a0=1", "\uff1d1+1", "+A1", "-A1", "@x", "- à faire"]) expect(isFormula(piege), piege).toBe(true);
    for (const sain of ["", "-", "+", "-5", "+12 %", "-1 200,50 €", "+33 1 23 45 67 89", "a=b", "x@exemple.fr"]) expect(isFormula(sain), sain).toBe(false);
  });
});
