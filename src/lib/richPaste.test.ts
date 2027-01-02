// @vitest-environment jsdom
// Ce qu'un collage mis en forme devient dans la zone de saisie (#1775). Le HTML est celui que
// donnent les logiciels, réduit à ce qui compte. Données fictives uniquement.

import { describe, expect, it, vi } from "vitest";
import collages from "./collages.json";
import { parseMarkdown, type RichNode } from "./markdown";
import { inFence, insertion, linkPaste, richPaste } from "./richPaste";

const markdown = (html: string) => richPaste(html)?.markdown ?? null;
const lines = (...all: string[]) => all.join("\n");
const text = (nodes: RichNode[]): string => nodes.map((n) => (typeof n === "string" ? n : n.tag === "br" ? "\n" : text(n.children))).join("");
/** Les cellules du tableau, telles qu'Alpaga les affiche. */
const shown = (md: string) => {
  const [table, ...rest] = parseMarkdown(md);
  if (rest.length || typeof table === "string" || table.tag !== "table") return null;
  return table.children.flatMap((part) => (typeof part === "string" ? [] : part.children)).map((row) => (typeof row === "string" ? [] : row.children.map((cell) => text([cell]))));
};

describe("un tableau", () => {
  // Excel : des classes, une largeur par colonne, et « &nbsp; » dans une cellule vide.
  const EXCEL = `<html xmlns:x="urn:schemas-microsoft-com:office:excel"><head><style>.xl65{font-weight:700}</style></head>
    <body><table border=0 cellpadding=0><!--StartFragment--><col width=87><tr height=20><td class=xl65>Site</td><td>Postes</td><td>Note</td></tr>
    <tr><td>Lyon</td><td align=right>12</td><td>&nbsp;</td></tr>
    <tr><td>A | B</td><td></td><td>ligne 1<br>
      ligne 2</td></tr><!--EndFragment--></table></body></html>`;

  it("de tableur : première ligne en en-tête, cellules vides, barres et retours à la ligne", () => {
    expect(richPaste(EXCEL)).toEqual({
      markdown: lines("| Site | Postes | Note |", "| --- | --- | --- |", "| Lyon | 12 |  |", "| A \\| B |  | ligne 1 ligne 2 |"),
      table: true,
      apart: [true, true],
    });
    expect(shown(markdown(EXCEL)!)).toEqual([["Site", "Postes", "Note"], ["Lyon", "12", ""], ["A | B", "", "ligne 1 ligne 2"]]);
  });

  it("dont une cellule a ce que le Markdown lirait : il s'affiche tel quel", () => {
    const cells = ["C:\\", "a\\|b", "*.pdf", "1. fin", "`x`", "<b>", "&lt;", "2 * 3", "a_b", "[x](y)", "~~", "| |"];
    const html = `<table><tr><td>t</td><td>u</td></tr>${cells.map((c) => `<tr><td>${c.replace(/&/g, "&amp;").replace(/</g, "&lt;")}</td><td>v</td></tr>`).join("")}</table>`;
    expect(shown(markdown(html)!)!.slice(1).map(([first]) => first)).toEqual(cells);
  });

  it("aux cellules fusionnées : le texte dans la première, les autres vides", () => {
    const html = "<table><tr><th colspan=2>2026</th><th>Total</th></tr><tr><td rowspan=2>Nord</td><td>1</td><td>2</td></tr><tr><td>3</td><td>4</td></tr></table>";
    expect(shown(markdown(html)!)).toEqual([["2026", "", "Total"], ["Nord", "1", "2"], ["", "3", "4"]]);
  });

  it("le gras et les liens d'une cellule restent ; l'en-tête, déjà en gras, n'en a pas deux fois", () => {
    const html = '<table><tr><td><b>Nom</b></td><td>Lien</td></tr><tr><td style="font-weight:bold">Total</td><td><a href="https://exemple.fr/a_(b)">voir</a></td></tr></table>';
    expect(markdown(html)).toBe(lines("| Nom | Lien |", "| --- | --- |", "| **Total** | [voir](https://exemple.fr/a_%28b%29) |"));
  });

  it("sans ses lignes et ses colonnes vides de la fin, ni ses lignes masquées", () => {
    const html = "<table><tr><td>a</td><td>b</td><td></td></tr><tr style='display:none'><td>x</td><td>y</td></tr><tr><td>c</td><td>d</td><td></td></tr><tr><td></td><td></td><td></td></tr></table>";
    expect(shown(markdown(html)!)).toEqual([["a", "b"], ["c", "d"]]);
  });

  it("une seule cellule, ligne ou colonne copiée n'est pas un tableau : le texte brut convient", () => {
    expect(markdown("<table><tr><td>12</td></tr></table>")).toBeNull();
    expect(markdown("<table><tr><td>a</td><td>b</td></tr></table>")).toBeNull();
    expect(markdown("<table><tr><td>a</td></tr><tr><td>b</td></tr></table>")).toBeNull();
  });

  it("de mise en page (un autre dedans) : son contenu se lit, sans barres", () => {
    const html = "<table><tr><td><table><tr><td><b>Bonjour</b></td></tr></table></td><td>à tous</td></tr></table>";
    expect(markdown(html)).toBe("**Bonjour**\nà tous");
  });

  it("trop grand pour s'afficher en tableau : texte brut", () => {
    const row = `<tr>${"<td>valeur</td>".repeat(10)}</tr>`;
    expect(markdown(`<table>${row.repeat(200)}</table>`)).toBeNull();
    expect(markdown("<table><tr><td colspan=99999999>a</td><td>b</td></tr><tr><td rowspan=99999999>c</td><td>d</td></tr></table>")).toBeNull();
  });
});

describe("un texte", () => {
  it("gras, italique, barré, code et lien, par balise ou par style", () => {
    expect(markdown("<p>Un <b>mot</b>, <i>un autre</i>, <s>barré</s>, <code>ls -l</code>.</p>")).toBe("Un **mot**, _un autre_, ~~barré~~, `ls -l`.");
    // Google Docs : tout est dans un <b> qui n'est pas gras.
    expect(markdown('<b style="font-weight:normal"><p><span style="font-weight:400">Un </span><span style="font-weight:700">mot</span></p></b>')).toBe("Un **mot**");
    expect(markdown("<p><b>gras <i>et italique</i></b></p>")).toBe("**gras _et italique_**");
  });

  it("une marque ne touche jamais un blanc, et deux passages voisins n'en font qu'un", () => {
    expect(markdown("<p>a<b> b </b>c <b>d</b><b>e</b></p>")).toBe("a **b** c **de**");
  });

  it("là où la marque s'afficherait, la mise en forme se perd, pas le texte", () => {
    const md = markdown("<p>pré<i>fix</i>e, <b>« oui »</b>suite et <a href='https://exemple.fr/'>lien</a></p>")!;
    expect(md).toBe("préfixe, « oui »suite et [lien](https://exemple.fr/)");
  });

  it("listes, imbriquées ou non, et numéro de départ", () => {
    expect(markdown("<ul><li>un</li><li>deux<ul><li>a</li><li>b</li></ul></li></ul>")).toBe(lines("- un", "- deux", "  - a", "  - b"));
    expect(markdown("<ol start=3><li><p>trois</p></li><ol><li>a</li></ol><li>quatre</li></ol>")).toBe(lines("3. trois", "   1. a", "4. quatre"));
  });

  it("listes de Word, qui n'en a pas les balises", () => {
    const item = (level: number, mark: string, text: string) =>
      `<p class=MsoListParagraph style='text-indent:-18.0pt;mso-list:l0 level${level} lfo1'><![if !supportLists]><span style='mso-list:Ignore'>${mark}<span>&nbsp;&nbsp; </span></span><![endif]>${text}</p>`;
    expect(markdown(item(1, "·", "un") + item(2, "o", "deux") + item(1, "·", "<b>trois</b>"))).toBe(lines("- un", "  - deux", "- **trois**"));
    // Relue, chaque liste garde ses éléments : rien ne devient du code, quel que soit le saut.
    for (const levels of [[2, 3, 2, 1], [1, 3, 3, 2], [3, 1, 9], [1, 2, 3, 4, 5, 6, 7, 8, 9]]) {
      const nodes = parseMarkdown(markdown(levels.map((level) => item(level, "12.", "<b>x</b>")).join(""))!);
      const tags = (some: RichNode[]): string[] => some.flatMap((n) => (typeof n === "string" ? [] : [n.tag, ...tags(n.children)]));
      expect(nodes).toHaveLength(1);
      expect(tags(nodes)).not.toContain("pre");
      expect(tags(nodes).filter((tag) => tag === "li")).toHaveLength(levels.length);
    }
    expect(markdown(item(1, "4.", "un") + item(1, "5.", "deux"))).toBe(lines("4. un", "5. deux"));
  });

  it("paragraphes, titres, citations et blocs de code, séparés d'une ligne vide", () => {
    expect(markdown("<h2><b>Titre</b></h2><p>Un<br>deux</p><blockquote><p>cité</p></blockquote><pre>a\n  b</pre>")).toBe(
      lines("## Titre", "", "Un", "deux", "", "> cité", "", "```", "a", "  b", "```"),
    );
  });

  it("un courriel : une ligne par <div>, et ses lignes vides", () => {
    expect(markdown("<div><b>Bonjour</b>,</div><div><br></div><div>un</div><div>deux</div>")).toBe(lines("**Bonjour**,", "", "un", "deux"));
  });

  it("un début de ligne qui ressemble à du Markdown ne change pas de sens", () => {
    for (const line of ["# a", "- b", "1. c", "> d", "---", "+ e"]) {
      const md = markdown(`<div>${line}</div><div><b>x</b></div>`)!;
      expect(parseMarkdown(md).map((n) => (typeof n === "string" ? n : n.tag))).toEqual(["p"]);
      expect(text(parseMarkdown(md))).toBe(`${line}\nx`);
    }
  });

  it("les espaces insécables restent", () => {
    expect(markdown("<p><b>Objet</b>&nbsp;: oui</p>")).toBe("**Objet**\u00a0: oui");
  });

  it("sans mise en forme, ou du code d'un éditeur : le texte brut convient", () => {
    for (const html of [
      "",
      "<p>Bonjour *à* tous</p><p>suite</p>",
      '<span style="color:red">rouge</span>',
      "<h1>Un titre seul</h1>",
      "<a href='https://exemple.fr/'>https://exemple.fr</a>",
      '<div style="font-family: Menlo, monospace; white-space: pre;"><div><span style="font-style: italic">// note</span></div></div>',
    ])
      expect(markdown(html), html).toBeNull();
  });
});

describe("exemples communs avec le moteur, qui en fait le HTML envoyé (unmarked.rs)", () => {
  it.each(collages.exemples)("$cas", ({ html, markdown: expected }) => expect(markdown(html)).toBe(expected));
});

describe("à sa place dans le message", () => {
  const table = richPaste("<table><tr><td>a</td><td>b</td></tr><tr><td>c</td><td>d</td></tr></table>")!;
  const words = richPaste("<b>mot</b>")!;

  it("un tableau a une ligne vide avant et après, sans en ajouter s'il y en a déjà", () => {
    expect(insertion(table, "", "")).toBe(`${table.markdown}\n\n`);
    expect(insertion(table, "Voici :", "Merci")).toBe(`\n\n${table.markdown}\n\n`);
    expect(insertion(table, "Voici :\n\n", "\n\nMerci")).toBe(table.markdown);
    expect(insertion(table, "Voici :\n", "\nMerci")).toBe(`\n${table.markdown}\n`);
  });

  it("des mots se collent dans la phrase", () => {
    expect(insertion(words, "Un ", " et")).toBe("**mot**");
  });

  it("dans un bloc de code ouvert, rien ne se convertit", () => {
    expect(inFence("```sql\nselect")).toBe(true);
    expect(inFence("```\na\n```\n")).toBe(false);
  });
});

describe("ce qui vient de n'importe où", () => {
  it("rien n'est chargé ni lancé, et seules les adresses web et e-mail font un lien", () => {
    const loaded = vi.fn();
    vi.stubGlobal("Image", loaded);
    const html = `<style>b{}</style><script>alert(1)</script><p onclick="x()"><img src="https://pisteur.exemple.fr/1.png" alt="logo" onerror="x()"><b>Un</b>
      <a href="javascript:alert(1)">deux</a> <a href="file:///C:/note.doc">trois</a> <a href="mailto:equipe@exemple.fr">écrire</a></p>
      <p style="display:none">caché</p>`;
    expect(markdown(html)).toBe("**Un** deux trois [écrire](mailto:equipe@exemple.fr)");
    expect(loaded).not.toHaveBeenCalled();
    vi.unstubAllGlobals();
  });

  it("une adresse ne ferme pas le lien avant l'heure", () => {
    expect(markdown('<a href="https://exemple.fr/a) [b](https://autre.exemple.fr">x [y]</a>')).toBe(
      "[x \\[y\\]](https://exemple.fr/a%29%20[b]%28https://autre.exemple.fr)",
    );
  });

  it("un texte qui se lit comme une autre adresse que la sienne ne fait pas de lien", () => {
    const link = (label: string, href: string) => markdown(`<p><b>Vu</b> <a href="${href}">${label}</a></p>`);
    for (const label of ["https://impots.exemple.fr", "www.impots.exemple.fr/a", "impots.exemple.fr", "voir https://impots.exemple.fr.", "https\u200b://impots.exemple.fr", "equipe@exemple.fr"])
      expect(link(label, "https://autre.exemple.org/x"), label).toBe(`**Vu** ${label}`);
    expect(link("equipe@exemple.fr", "mailto:autre@exemple.org")).toBe("**Vu** equipe@exemple.fr");
    // Le même site, un nom de fichier ou des mots : le lien reste.
    for (const label of ["https://exemple.fr/…", "exemple.fr", "rapport.pdf", "le plan"])
      expect(link(label, "https://exemple.fr/long?a=1"), label).toBe(`**Vu** [${label}](https://exemple.fr/long?a=1)`);
  });

  it("ce qui ne se voit pas ne se colle pas", () => {
    for (const hidden of ["style='display:none'", "style='visibility:hidden'", "style='font-size:0'", "style='font-size:0px'", "style='mso-hide:all'", "hidden"]) {
      expect(markdown(`<p><b>Vu</b><span ${hidden}> secret</span></p>`), hidden).toBe("**Vu**");
      expect(markdown(`<div ${hidden}><ul><li>secret</li></ul><h2>secret</h2><pre>secret</pre></div><p><b>Vu</b></p>`), hidden).toBe("**Vu**");
      expect(shown(markdown(`<table><tr><td>a</td><td>b</td></tr><tr ${hidden}><td>secret</td><td>secret</td></tr><tr><td>c<i ${hidden}>secret</i></td><td>d</td></tr></table>`)!)!.flat().join(""), hidden).toBe("abcd");
    }
    // Un courriel met ses cellules en taille zéro, et leur contenu à la sienne.
    expect(markdown("<table><tr><td style='font-size:0px'><div style='font-size:13px'><b>Bonjour</b></div></td></tr></table>")).toBe("**Bonjour**");
    expect(markdown("<p style='font-size:0'><b style='font-size:120%'>secret</b><b style='font-size:1rem'>Vu</b></p>")).toBe("**Vu**");
  });

  it("une personne citée redevient du texte : collée, elle ne serait pas prévenue", () => {
    expect(markdown('<p><b>Vu</b> par <a href="https://matrix.to/#/@alice:exemple.fr">Alice Martin</a></p>')).toBe("**Vu** par Alice Martin");
  });

  it("au-delà de ce qu'Alpaga met en forme, le texte brut convient ; en deçà, un texte piégé se lit", () => {
    expect(markdown(`<p><b>a</b>${"x".repeat(10_000)}</p>`)).toBeNull();
    expect(markdown("<b>x</b>".repeat(250_001))).toBeNull();
    // Des insécables en nombre : elles comptent, et le texte ne se relit pas pour chacune (QUALITE, 12 s).
    const started = performance.now();
    expect(markdown(`<b>a${"\u00a0".repeat(160_000)}b</b>`)).toBeNull();
    expect(markdown(`<b>a${"\u00a0".repeat(9_900)}b</b>`)).toContain("**a\u00a0");
    expect(markdown(`<a href="https://exemple.fr/">a${"\u00a0".repeat(9_900)}b</a>`)).toContain("[a\u00a0");
    expect(performance.now() - started).toBeLessThan(2_000);
    const trap = "<b>*_~`[</b><i>x</i>".repeat(400);
    const md = markdown(`<p>${trap}<a href="https://exemple.fr/">fin</a></p>`)!;
    expect(text(parseMarkdown(md)) === `${"*_~`[x".repeat(400)}fin`).toBe(true);
  });
});

describe("une adresse collée sur un texte choisi (#2005)", () => {
  const URL = "https://exemple.fr/note";
  /** Le texte choisi est entre « ‹ » et « › » ; rend la saisie après le collage, ou null si le navigateur s'en charge. */
  const coller = (saisie: string, adresse = URL) => {
    const [before, selected, after] = saisie.split(/[‹›]/);
    const link = linkPaste(adresse, before, selected, after);
    return link && before + link + after;
  };

  it("en fait un lien, sans les blancs ni la puce de la ligne", () => {
    expect(coller("Voir ‹le compte rendu›.")).toBe(`Voir [le compte rendu](${URL}).`);
    expect(coller("Voir ‹le **compte** rendu › ici", ` ${URL}\n`)).toBe(`Voir [le **compte** rendu](${URL})  ici`);
    expect(coller("‹- le compte rendu›")).toBe(`- [le compte rendu](${URL})`);
    expect(coller("‹> 1. le compte rendu›")).toBe(`> 1. [le compte rendu](${URL})`);
    // Des parenthèses dans l'adresse, et un lien de Tchap.
    for (const adresse of ["https://exemple.fr/a_(b)", "https://matrix.to/#/!salon:exemple.fr?via=exemple.fr"])
      expect(coller("‹ici›", adresse)).toBe(`[ici](${adresse})`);
    // À côté d'un lien vers la même adresse.
    expect(coller(`[a](${URL}) et ‹b›`)).toBe(`[a](${URL}) et [b](${URL})`);
  });

  it("remplace une adresse, du code, ou l'adresse d'un lien", () => {
    for (const saisie of [
      "‹https://ancien.exemple.fr›", "‹www.exemple.org›", "‹`ls`›", "`‹ls› -l`", "```\n‹ls›\n```", "```\nls ‹-l›",
      "[texte](‹url›)", "[texte](‹https://ancien.exemple.fr›)", "[‹texte›](https://ancien.exemple.fr)", "voir ‹[texte](https://ancien.exemple.fr)›", "‹écrire [ici](mailto:a@exemple.fr)›",
    ])
      expect(coller(saisie), saisie).toBeNull();
  });

  it("ne fait pas de lien qui tromperait, ni qui ne s'afficherait pas", () => {
    for (const saisie of ["‹banque.exemple.org›", "‹**banque**.exemple.org›", "‹voir https://banque.exemple.org›", "‹un\ndeux›", "‹un\n\ndeux›", "‹- un\n- deux›", "‹a] b›", "‹   ›", "‹›"])
      expect(coller(saisie), saisie).toBeNull();
    for (const adresse of ["", "exemple.fr", "voir https://exemple.fr", "https://exemple.fr https://exemple.org", "https://exemple.fr/a)b", "javascript:alert(1)", "mailto:a@exemple.fr"])
      expect(coller("‹ici›", adresse), adresse).toBeNull();
  });
});
