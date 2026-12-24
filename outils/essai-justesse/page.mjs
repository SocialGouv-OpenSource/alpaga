// Ce que la page fait d'un texte dicté : `commandes.js` et `oreille.js` tels quels, et le
// parcours de `mur.js` (`comprendre`, `lancer`), sans l'affichage.

import { creerCommandes, departementsDe, normaliser } from "../../src-tauri/src/parc/commandes.js";
import { creerProches, merite, sonore } from "../../src-tauri/src/parc/oreille.js";

const PAR_PAGE = 12;

/** Le nombre de lettres à changer pour passer d'un texte à l'autre. */
function distance(a, b) {
  let ligne = Array.from({ length: b.length + 1 }, (_, i) => i);
  for (let i = 1; i <= a.length; i++) {
    const suite = [i];
    for (let j = 1; j <= b.length; j++)
      suite[j] = Math.min(suite[j - 1] + 1, ligne[j] + 1, ligne[j - 1] + (a[i - 1] !== b[j - 1]));
    ligne = suite;
  }
  return ligne[b.length];
}

export function creerPage(donnees) {
  const produits = departementsDe(donnees).flatMap((d) => donnees.filter((p) => p.departement === d));
  const interpreter = creerCommandes(produits);
  const proches = creerProches(produits);
  const incertain = (suite) => suite.action === "inconnu" || suite.confirmer === true;

  /** `lancer` de mur.js : ce qui change à l'écran, ou `null`. `liste` : une liste est ouverte. */
  function lancer(suite, liste) {
    if (suite.action === "inconnu" || suite.action === "vide") return null;
    if (suite.action === "choisir") {
      const visible = liste && suite.n >= 1 && suite.n <= PAR_PAGE ? liste[suite.n - 1] : undefined;
      return visible === undefined ? null : { fiche: produits[visible].nom };
    }
    if (suite.action !== "groupe") return { ordre: suite.action, sens: suite.sens };
    if (!suite.ids.length) return null;
    if (suite.ids.length === 1 && !suite.confirmer) return { fiche: produits[suite.ids[0]].nom };
    return { liste: suite.ids.map((i) => produits[i].nom), titre: suite.titre };
  }

  return {
    /** Ce que donne un texte tapé juste : l'attendu d'un ordre. */
    juste: (texte) => lancer(interpreter(texte, { dicte: true })),
    ouvrirForet: () => produits.map((_, i) => i).filter((i) => produits[i].departement === "Forêt"),

    /** `comprendre` de mur.js : un effet, `null`, ou des noms à relire. */
    comprendre(texte, seconde, liste) {
      const suite = interpreter(texte, { dicte: true });
      if (incertain(suite) && !seconde && merite(texte)) return { relire: proches(texte).map((i) => produits[i].nom) };
      if (suite.action === "inconnu" && !merite(texte)) return { effet: null };
      return { effet: lancer(suite, liste) };
    },

    /**
     * Ce texte resté sans effet était-il à un rien d'un ordre connu ? « lettre » : une seule
     * lettre ajoutée, ôtée ou changée, et la page y lit un ordre. « son » : une seule lettre
     * d'écart avec un des ordres `connus`, dans l'écriture sonore d'`oreille.js`. Sinon `null`.
     * Ouvrir un produit ne compte que si c'est lui qui était demandé (`voulu`).
     */
    presque(texte, connus, voulu) {
      const estOrdre = (effet) =>
        effet !== null &&
        (effet.ordre !== undefined || (effet.liste && !/^(Quel produit|Vouliez)/.test(effet.titre)) || JSON.stringify(effet) === JSON.stringify(voulu));
      const entendu = normaliser(texte);
      if (entendu.length < 4) return null;
      const lettres = "abcdefghijklmnopqrstuvwxyz0123456789";
      for (let i = 0; i <= entendu.length; i++) {
        const [debut, fin] = [entendu.slice(0, i), entendu.slice(i)];
        const essais = [debut + fin.slice(1), ...[...lettres].flatMap((l) => [debut + l + fin, debut + l + fin.slice(1)])];
        if (essais.some((essai) => essai && estOrdre(lancer(interpreter(essai, { dicte: true }))))) return "lettre";
      }
      return connus.some((connu) => distance(sonore(texte), sonore(connu)) <= 1) ? "son" : null;
    },
  };
}
