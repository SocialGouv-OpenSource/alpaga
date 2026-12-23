// Le champ du secret d'une intégration : ce qu'il montre, selon ce que dit le moteur.

import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { Ouvrir, Secret } from "./CasesOnglets";
import type { SecretAttendu } from "./reglage";

const rendu = (etat: SecretAttendu["etat"]) =>
  renderToStaticMarkup(<Secret cle="notes" secret={{ libelle: "Clé d’accès", pour: "serveur.exemple.fr", etat }} />);

it("un onglet fermé se rouvre depuis les réglages, par son nom", () => {
  const c = { cle: "notes", titre: "Notes (essai)", description: "", actif: true, onglet: "Notes" };
  expect(renderToStaticMarkup(<Ouvrir c={c} />)).toMatch(/<button type="button"[^>]*>Ouvrir Notes<\/button>/);
});

describe("secret d'une intégration", () => {
  it("sans clé : un champ masqué, nommé, qui dit où elle ira", () => {
    const page = rendu("absent");
    expect(page).toContain("Aucune clé n’est enregistrée.");
    expect(page).toMatch(/<label[^>]* for="([^"]+)"[^>]*>Clé d’accès<\/label><input id="\1"[^>]* type="password"[^>]* value=""/);
    expect(page).toContain("envoyée à serveur.exemple.fr seulement");
    expect(page).not.toContain("Supprimer");
  });

  it("clé enregistrée : on la remplace ou on la supprime, on ne la relit pas", () => {
    const page = rendu("garde");
    expect(page).toContain("Une clé est enregistrée.");
    expect(page).toContain("Remplacer");
    expect(page).toContain("Supprimer");
    expect(page).not.toContain("<input");
  });

  it("clé d'un autre serveur, trousseau muet : chacun sa phrase", () => {
    expect(rendu("autre")).toContain("celle d’un autre serveur");
    expect(rendu("illisible")).toContain("Le trousseau de ce poste n’a pas répondu.");
  });
});
