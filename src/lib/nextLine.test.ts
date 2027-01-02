// Passer à la ligne dans une liste ou une citation (#2007). « | » est le curseur.

import { describe, expect, it } from "vitest";
import { parseMarkdown } from "./markdown";
import { nextLine } from "./nextLine";

/** La saisie après le passage à la ligne, ou null si rien ne change de l'ordinaire. */
const apres = (saisie: string) => {
  const caret = saisie.indexOf("|");
  const value = saisie.replace("|", "");
  const edit = nextLine(value, caret);
  return edit && `${value.slice(0, edit.start)}${edit.text}|${value.slice(edit.end)}`;
};

describe("nextLine", () => {
  it("écrit la puce, le numéro suivant ou « > »", () => {
    for (const [saisie, attendu] of [
      ["- un|", "- un\n- |"],
      ["* un|", "* un\n* |"],
      ["- un\n  - deux|", "- un\n  - deux\n  - |"],
      ["1. un|", "1. un\n2. |"],
      ["9) neuf|", "9) neuf\n10) |"],
      ["> cité|", "> cité\n> |"],
      ["> 1. un|", "> 1. un\n> 2. |"],
      ["Avant\n- un| deux\n- trois", "Avant\n- un\n- | deux\n- trois"],
      ["- |un", "- \n- |un"],
    ])
      expect(apres(saisie), saisie).toBe(attendu);
  });

  it("efface un élément vide, et la suite sort de la liste", () => {
    for (const [saisie, attendu] of [
      ["- un\n- |", "- un\n\n|"],
      ["1. un\n2. |  \nfin", "1. un\n\n|\nfin"],
      ["- un\n  - |", "- un\n\n|"],
      ["> cité\n> |", "> cité\n\n|"],
      // Rien au-dessus, ou déjà une ligne vide : pas une de plus.
      ["- |", "|"],
      ["Avant\n\n- |", "Avant\n\n|"],
    ])
      expect(apres(saisie), saisie).toBe(attendu);
    const suite = parseMarkdown(apres("- un\n- |")!.replace("|", "suite"));
    expect(suite.map((n) => (typeof n === "string" ? n : n.tag))).toEqual(["ul", "p"]);
  });

  it("ne change rien ailleurs : texte, titre, gras, code, curseur devant la puce", () => {
    for (const saisie of ["texte|", "|", "|- un", "-| un", "-un|", "**gras**|", "### titre|", "3.5|", "---|", "- un\nsuite|", "```\n- un|\n```", "```|"])
      expect(apres(saisie), saisie).toBeNull();
  });
});
