// Ce que la page fait d'un texte dicté : `commandes.js` et `oreille.js` tels quels, et le
// parcours de `mur.js` (`comprendre`, `lancer`), sans l'affichage.

import { creerCommandes, departementsDe } from "../../src-tauri/src/parc/commandes.js";
import { creerProches, merite, sonore } from "../../src-tauri/src/parc/oreille.js";

const PAR_PAGE = 12;

/** Comme `VERBE` d'`oreille.js`, qui ne l'exporte pas. */
const VERBE = /^\W*(zoo?m\w*|ouvr\w*|affich\w*|montr\w*|cherch\w*|trouv\w*)\W*(moi\b\W*)?(sur\b\W*)?/i;
/** Les seuils de la règle des candidats, fixés avant la première lecture. */
const NET = 0.25;
const AVANCE = 0.15;
const PROCHE = 0.4;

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

export function creerPage(donnees) {
  const produits = departementsDe(donnees).flatMap((d) => donnees.filter((p) => p.departement === d));
  const interpreter = creerCommandes(produits);
  const proches = creerProches(produits);
  const formes = produits.map((p) => [p.nom, ...(p.alias ?? [])].map(sonore));
  // Un département s'entend aussi : il concourt avec les noms.
  const departements = departementsDe(produits);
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
     * La règle des trois candidats, sans seconde lecture.
     * 1. Le premier texte se comprend sans doute : il agit, comme aujourd'hui.
     * 2. Sinon, s'il ne vaut pas une seconde lecture (`merite`), rien de plus qu'aujourd'hui.
     * 3. Sinon, le premier des autres textes qui se comprend sans doute agit.
     * 4. Sinon, chaque nom et chaque département prend son plus petit écart sonore aux trois
     *    textes. Un gagnant net (écart de 0,25 au plus, 0,15 d'avance sur le suivant) s'ouvre ;
     *    sinon les noms à 0,4 au plus forment une liste, douze au plus ; sinon rien.
     */
    comprendreCandidats(textes, liste) {
      const [premiere, ...autres] = textes.map((texte) => interpreter(texte, { dicte: true }));
      if (!incertain(premiere)) return { effet: lancer(premiere, liste) };
      if (!merite(textes[0])) return { effet: lancer(premiere, liste) };
      const sure = autres.find((suite) => !incertain(suite) && lancer(suite, liste));
      if (sure) return { effet: lancer(sure, liste) };
      const entendus = textes.map((texte) => sonore(texte.replace(VERBE, ""))).filter(Boolean);
      if (!entendus.length) return { effet: null };
      const plusPres = (siennes) => Math.min(...siennes.flatMap((f) => entendus.map((e) => ecart(e, f))));
      const classes = [
        ...formes.map((siennes, i) => ({ d: plusPres(siennes), nom: produits[i].nom })),
        ...departements.map((departement) => ({ d: plusPres([sonore(departement)]), departement })),
      ].sort((a, b) => a.d - b.d);
      const [gagnant, suivant] = classes;
      if (gagnant.d <= NET && suivant.d - gagnant.d >= AVANCE)
        return { effet: gagnant.nom ? { fiche: gagnant.nom } : lancer(interpreter(gagnant.departement), liste) };
      const noms = classes.filter(({ d, nom }) => nom && d <= PROCHE).slice(0, PAR_PAGE).map(({ nom }) => nom);
      return { effet: noms.length ? { liste: noms, titre: "Vouliez-vous dire…" } : null };
    },
  };
}
