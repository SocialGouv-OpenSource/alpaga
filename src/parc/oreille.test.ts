// Les noms qui sonnent comme ce qu'on a cru entendre, sur le jeu inventé.

import { describe, expect, it } from "vitest";
import { PROCHES, creerProches, merite, sonore } from "../../src-tauri/src/parc/oreille.js";
import demonstration from "../../src-tauri/src/parc/demonstration.json";

const { produits } = demonstration;
const proches = creerProches(produits);

describe("seconde lecture du PARC", () => {
  it("deux écritures du même son se ressemblent", () => {
    for (const [a, b] of [["Bigorneau", "bigornot"], ["Écluse", "éclusse"], ["Téléphérique", "télé férik"], ["Coquelicot", "cocliko"], ["Edelweiss", "édelvess"]])
      expect(Math.abs(sonore(a).length - sonore(b).length), `${a} ${b}`).toBeLessThanOrEqual(1);
    expect(sonore("Nénuphar")).toBe(sonore("nénufard"));
    // Les lettres muettes s'en vont à la fin seulement, toutes, et ne laissent parfois rien.
    expect(["Bastide", "Tétards", "têtes", ""].map(sonore)).toEqual(["basti", "tetar", "", ""]);
  });

  it("le bon nom est parmi les plus proches de ce qui est mal écrit", () => {
    for (const [entendu, nom] of [
      ["Zoom sur, Bigue or no", "Bigorneau"],
      ["Zoom sur, Néné, Fard", "Nénuphar"],
      ["Ouvre bel vais d’air", "Belvédère"],
      ["Zoome sur, Coque Lico", "Coquelicot"],
      ["Zoom sur Chaque moi en ligne", "Chamois en ligne"],
      ["Zoome sur guichet unique des changes", "Gué"],
    ]) {
      const rangs = proches(entendu);
      expect(rangs).toHaveLength(PROCHES);
      expect(rangs.map((i) => produits[i].nom), entendu).toContain(nom);
    }
  });

  it("« fais un zoom sur » vaut « zoome sur », à toutes les personnes", () => {
    for (const verbe of ["Fais un zoom sur", "Faites un zoom sur", "Faire un zoom, sur"]) {
      expect(merite(`${verbe} le grand machin`), verbe).toBe(true);
      expect(proches(`${verbe} Bigue or no`), verbe).toEqual(proches("Zoome sur Bigue or no"));
    }
    expect(merite("Fais un point avec eux demain.")).toBe(false);
  });

  it("une conversation n'est jamais relue : l'indice lui ferait dire un nom", () => {
    for (const texte of ["Zoom sur, Fard", "ouvrez le machin", "Nénufar", "le far"]) expect(merite(texte), texte).toBe(true);
    for (const texte of ["", "On se retrouve à quatorze heures pour le point.", "Je te rappelle dans cinq minutes."]) expect(merite(texte), texte).toBe(false);
  });
});
