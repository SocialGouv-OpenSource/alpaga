import { describe, expect, it } from "vitest";
import { linkDestination, textShowsDestination } from "./links";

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
