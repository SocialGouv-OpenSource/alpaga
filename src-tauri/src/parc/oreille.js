// Le PARC : les noms qui sonnent comme ce qu'on a cru entendre. Un nom rare s'écrit rarement
// bien du premier coup ; le moteur relit alors la phrase avec ces noms-là en indice. Module
// pur (`src/parc/oreille.test.ts`).

import { normaliser } from "./commandes.js";

/** Noms proposés pour une seconde lecture. */
export const PROCHES = 12;

/** Sans les lettres muettes de la fin. Une expression régulière relirait chaque suite de ces lettres. */
function sansFinMuette(texte) {
  let fin = texte.length;
  while (fin && "tdse".includes(texte[fin - 1])) fin--;
  return texte.slice(0, fin);
}

/** Écriture sonore, grossière : « Nénuphar » et « nénufard » s'y ressemblent. */
export function sonore(texte) {
  const entier = normaliser(texte)
    .replace(/ph/g, "f")
    .replace(/[cs]h/g, "x")
    .replace(/qu?|c(?=[^eiy]|$)/g, "k")
    .replace(/c/g, "s")
    .replace(/g(?=[eiy])/g, "j")
    .replace(/eau|au/g, "o")
    .replace(/ai|ei/g, "e")
    .replace(/y/g, "i")
    .replace(/z/g, "s")
    .replace(/h/g, "");
  return sansFinMuette(entier).replace(/(.)\1+/g, "$1");
}

function ecart(a, b) {
  let ligne = Array.from({ length: b.length + 1 }, (_, i) => i);
  for (let i = 1; i <= a.length; i++) {
    const suite = [i];
    for (let j = 1; j <= b.length; j++)
      suite[j] = Math.min(suite[j - 1] + 1, ligne[j] + 1, ligne[j - 1] + (a[i - 1] !== b[j - 1]));
    ligne = suite;
  }
  return ligne[b.length] / Math.max(a.length, b.length, 1);
}

const VERBE = /^\W*(fai(?:s|tes|re)\s+un\s+zoo?m|zoo?m\w*|ouvr\w*|affich\w*|montr\w*|cherch\w*|trouv\w*)\W*(moi\b\W*)?(sur\b\W*)?/i;

/**
 * Ce texte, resté sans effet, vaut-il une seconde lecture ? Un ordre qui commence par un
 * verbe, ou quelques mots. Jamais une phrase de conversation : l'indice lui ferait dire un nom.
 */
export const merite = (texte) => VERBE.test(texte) || (texte.trim() !== "" && texte.trim().split(/\s+/).length <= 3);

/** Prépare la recherche pour ces produits. Rend les rangs des plus proches, le meilleur d'abord. */
export function creerProches(produits) {
  const formes = produits.map((p) => [p.nom, ...(p.alias ?? [])].map(sonore));
  return function proches(texte) {
    const entendu = sonore(texte.replace(VERBE, ""));
    return formes
      .map((siennes, i) => ({ i, d: Math.min(...siennes.map((forme) => ecart(entendu, forme))) }))
      .sort((a, b) => a.d - b.d)
      .slice(0, PROCHES)
      .map(({ i }) => i);
  };
}
