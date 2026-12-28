// Signature mail « Me contacter sur Tchap » : le HTML produit se colle
// dans la messagerie de l’agent, et s’affiche tel quel dans l’aperçu du compte.
// RGAA 5.3 (#1473) : ce tableau n’est là que pour la mise en page, il ne doit
// pas se présenter comme un tableau de données.

import { describe, expect, it } from "vitest";
import { signatureHtml } from "./signature";

const LIEN = "https://matrix.to/#/@vous:exemple.fr";

describe("signatureHtml", () => {
  it("le tableau de mise en page porte role=« presentation » (RGAA 5.3)", () => {
    expect(signatureHtml(LIEN)).toContain('<table role="presentation"');
  });

  it("un seul tableau, sans en-tête ni légende : une mise en page, pas des données", () => {
    const html = signatureHtml(LIEN);
    expect(html.match(/<table/g)).toHaveLength(1);
    expect(html).not.toContain("<th");
    expect(html).not.toContain("<caption");
  });

  it("le lien vers le compte est échappé", () => {
    expect(signatureHtml('https://matrix.to/#/@vous:exemple.fr?a="&b')).toContain(
      'href="https://matrix.to/#/@vous:exemple.fr?a=&#34;&#38;b"',
    );
  });
});
