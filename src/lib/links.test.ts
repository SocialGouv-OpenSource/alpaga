import { describe, expect, it } from "vitest";
import { firstLink, linkDestination, textShowsDestination } from "./links";
import { messageLinks } from "./markdown";

describe("linkDestination", () => {
  it("donne le site d'une adresse web, l'adresse d'un lien mailto", () => {
    expect(linkDestination("https://docs.numerique.gouv.fr/docs/42/")).toBe("docs.numerique.gouv.fr");
    expect(linkDestination("http://www.exemple.fr")).toBe("www.exemple.fr");
    expect(linkDestination("mailto:Contact@Exemple.fr?subject=Bonjour")).toBe("contact@exemple.fr");
  });

  it("montre la forme technique d'un site hors de l'alphabet latin", () => {
    // « \u0430 » cyrillique.
    expect(linkDestination("https://p\u0430ypal.com/")).toBe("xn--pypal-4ve.com");
  });

  it("ne donne rien pour une adresse illisible ou d'un autre type", () => {
    expect(linkDestination("pas une adresse")).toBeNull();
    expect(linkDestination("javascript:alert(1)")).toBeNull();
  });
});

describe("textShowsDestination", () => {
  const href = "https://docs.numerique.gouv.fr/docs/42/";

  it("oui quand le texte est l'adresse, ou une adresse du même site", () => {
    expect(textShowsDestination(href, href)).toBe(true);
    expect(textShowsDestination("docs.numerique.gouv.fr/docs/42", href)).toBe(true);
    expect(textShowsDestination("Docs.Numerique.gouv.fr", href)).toBe(true);
    expect(textShowsDestination("exemple.fr", "https://www.exemple.fr/page")).toBe(true);
    expect(textShowsDestination("contact@exemple.fr", "mailto:contact@exemple.fr")).toBe(true);
  });

  it("non quand le texte dit autre chose ou mène ailleurs", () => {
    expect(textShowsDestination("Plan de migration", href)).toBe(false);
    expect(textShowsDestination("le document", href)).toBe(false);
    expect(textShowsDestination("", href)).toBe(false);
    expect(textShowsDestination("https://impots.gouv.fr", "https://exemple.com/impots")).toBe(false);
    expect(textShowsDestination("impots.gouv.fr", "https://impots.gouv.fr.exemple.com/")).toBe(false);
    expect(textShowsDestination("autre@exemple.fr", "mailto:contact@exemple.fr")).toBe(false);
  });

  it("non pour un identifiant devant le site, ou un site hors de l'alphabet latin", () => {
    const piege = "https://impots.gouv.fr@exemple.com/";
    expect(textShowsDestination(piege, piege)).toBe(false);
    expect(textShowsDestination("p\u0430ypal.com", "https://p\u0430ypal.com/")).toBe(false);
  });
});

describe("firstLink (#16)", () => {
  it("le premier lien web, sans la ponctuation qui le suit", () => {
    expect(firstLink("Le compte rendu : https://docs.exemple.fr/cr-jeudi.")).toBe("https://docs.exemple.fr/cr-jeudi");
    expect(firstLink("(voir https://exemple.fr/a?b=1) et https://autre.fr")).toBe("https://exemple.fr/a?b=1");
    expect(firstLink("« https://exemple.fr/page »")).toBe("https://exemple.fr/page");
  });

  it("pas celui qu'un autre texte cache : sa page ne se lit pas toute seule (#1775)", () => {
    expect(firstLink("[cliquez ici](https://exemple.fr/reinitialiser?jeton=abc123)")).toBeNull();
    expect(firstLink("[cliquez ici](<https://exemple.fr/a>)")).toBeNull();
    expect(firstLink("[ici](https://exemple.fr/a) ou https://exemple.fr/b")).toBe("https://exemple.fr/b");
    expect(firstLink("[https://exemple.fr/c](https://exemple.fr/c?jeton=1)")).toBe("https://exemple.fr/c");
  });

  // L'aperçu et le parseur doivent s'accorder : ce que le message cache, l'aperçu ne le lit pas.
  const jeton = "https://exemple.fr/reinitialiser?jeton=abc123";
  it.each([
    `[cliquez ici]( ${jeton})`,
    `[cliquez ici](\t${jeton})`,
    `[cliquez ici]( <${jeton}>)`,
    `[cliquez ici]( \u00a0 \t ${jeton} "titre" )`,
    `[cliquez ici](<${jeton}> (titre))`,
    `![image]( ${jeton})`,
    `[[1] et [2]]( ${jeton})`,
    `[a \\] b]( ${jeton})`,
    `> [cliquez\n> ici]( ${jeton})`,
    `| a |\n| - |\n| [ici]( ${jeton}) |`,
    `**[ici]( ${jeton})**`,
  ])("une adresse que le message cache n'a pas d'aperçu : %j", (texte) => {
    expect(messageLinks(texte)).toEqual([{ href: jeton, label: expect.any(String) }]);
    expect(firstLink(texte)).toBeNull();
    expect(firstLink(`${texte}\n\nhttps://exemple.fr/b`)).toBe("https://exemple.fr/b");
  });

  it.each([
    ["adresse du titre", `[ici](https://exemple.fr/a "${jeton}")`],
    ["adresse que le rendu refuse", `[ici](< ${jeton}>)`],
    ["lien en cours de frappe", `[ici]( ${jeton}`],
    ["adresse à la ligne suivante", `[ici](\n${jeton})`],
    ["parenthèse échappée", `[ici](a\\) ${jeton})`],
  ])("dans le doute, pas d'aperçu : %s", (_, texte) => expect(firstLink(texte)).toBeNull());

  it("un lien caché n'en cache pas un autre", () => {
    expect(firstLink(`[ici]( ${jeton}) ou https://exemple.fr/b`)).toBe("https://exemple.fr/b");
    expect(firstLink(`[ici](https://exemple.fr/a_(c)) (https://exemple.fr/b)`)).toBe("https://exemple.fr/b");
    expect(firstLink(`[ici](https://exemple.fr/a\n\nhttps://exemple.fr/b`)).toBe("https://exemple.fr/b");
  });

  it("rien sans lien web", () => {
    expect(firstLink("Rien ici, ni ftp://serveur ni mailto:a@b.fr")).toBeNull();
    expect(firstLink("")).toBeNull();
  });
});
