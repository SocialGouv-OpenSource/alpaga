// Le PARC : ce qu'une commande écrite veut dire. Tout est décidé ici, par des règles fixes :
// rien ne part vers un service. Module pur, sans page : il s'essaie seul
// (`src/parc/commandes.test.ts`).

/** Un nom a 80 lettres au plus (`parc.rs`), et trois fautes au plus : au-delà, rien à rapprocher. */
const PLUS_LONG = 83;
/** Un reste de deux lettres au plus est dans trop de noms pour en désigner un. */
const RESTE = 2;

/** Les listes que le fichier des produits désigne par leur rang (`parc.rs`). */
export const PHASES = [
  "Amélioration continue",
  "Maintien en condition opérationnelle",
  "En développement",
  "Décommissionnement demandé",
  "En cadrage",
  "En sommeil",
  "En cours de transfert",
];
export const AUDIENCES = [
  "Moins de 1 000",
  "1 000 à 10 000",
  "10 001 à 100 000",
  "100 001 à 1 million",
  "Plus d’un million",
  "Non applicable",
  "Non renseigné",
];
const AU_DELA_DE_CENT_MILLE = [3, 4];
const PLUS_D_UN_MILLION = 4;

/** Ce qui compte dans un nom ou une commande : lettres et chiffres, sans accent ni casse. */
export function normaliser(texte) {
  return texte
    .toLowerCase()
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "")
    .replace(/œ/g, "oe")
    .replace(/\b(?:version|v)\s*(un|deux|trois|[1-9])\b/g, "v$1")
    .replace(/vun\b/g, "v1")
    .replace(/(^|[^a-z]|v)deux\b/g, "$12")
    .replace(/(^|[^a-z]|v)trois\b/g, "$13")
    .replace(/[^a-z0-9]/g, "");
}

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

const RETOUR = /^(dezoom(e|er|ez)?|retour|revenir|reviens|revenez|retourenarriere|(fermer?|fermez)lafiche|precedentniveau)$/;
const MUR =
  /^((retour|revenir)?(au|surle|le)?mur|(retoural?)?accueil|(affiche[rz]?)?tout(afficher)?|(retourala)?vuedensemble|touslesproduits|dezoome[rz]?(tout|completement))$/;
const SILENCE = /^(arrete[rz]?|coupe[rz]?|stop)(le)?micro(sil[tv](e|ous)plait|svp)?$/;
const SUIVANT = /^(fiche|produit|page|choix|le|la)?(suivant|suivante|apres)$/;
const PRECEDENT = /^(fiche|produit|page|choix|le|la)?(precedent|precedente|avant)$/;
const ORDRE = [
  "premier",
  "deuxieme",
  "troisieme",
  "quatrieme",
  "cinquieme",
  "sixieme",
  "septieme",
  "huitieme",
  "neuvieme",
  "dixieme",
  "onzieme",
  "douzieme",
];
const VERBE =
  /^(?:fai(?:s|tes|re)unzoom|zoom(?:er|ez|e)?|focus|ouvr(?:ir|ez|e)(?:moi)?|affich(?:er|ez|e)(?:moi)?|montr(?:er|ez|e)(?:moi)?|cherch(?:er|ez|e)(?:moi)?|trouv(?:er|ez|e)(?:moi)?|voir)(?:sur)?/;
const DEPARTEMENT = /^(?:le)?(?:departement|domaine)/;
const OBJET =
  /^(?:lafiche(?:duproduit|de|du)?|leproduit|l?application|lesapplications|lesproduits|ledepartement|departement|ledomaine|domaine)/;
const PAR_PHASE = [
  /^(en)?ameliorationcontinue$/,
  /^(en)?(maintenance|mco|maintienenconditionoperationnelle)$/,
  /^(en)?(build|developpement|construction)$/,
  /^(en)?(decom|decommissionnement)(demandee?)?$/,
  /^(en)?cadrage$/,
  /^(en)?(sommeil|veille)$/,
  /^(encoursde|en)?transfert$/,
];

/** Les ordres d'audience : au clavier, ces mots suffisent, où qu'ils soient. */
const PAR_AUDIENCE = [
  [/plusd(?:un|e1|1)(?:million|000000)/, "Plus d’un million d’utilisateurs par an", [PLUS_D_UN_MILLION]],
  [/plusde(?:100000|100mille|centmille)/, "Plus de 100 000 utilisateurs par an", AU_DELA_DE_CENT_MILLE],
];
/** Dictés, ils se disent aussi dans une conversation. Seules ces formes, autour d'eux, font un ordre. */
const PRODUITS = /^(?:tous)?(?:(?:les|des|quels|quelles)?(?:produits|applications)|ceux|celles)/;
const LIEN = /^(?:qui)?(?:ont|avec|ayant|de|a)?$/;
const UNITE = /^(?:(?:d|de)?(?:utilisateurs|utilisatrices|usagers|agents|personnes))?(?:paran|annuels)?$/;

/** Rien d'autre qu'un ordre autour de `[debut, fin[` ? `annonce` : un verbe ou « les produits » précédait. */
function seul(cle, debut, fin, annonce) {
  const avant = cle.slice(0, debut);
  const lien = avant.replace(PRODUITS, "");
  return (avant === "" || ((annonce || lien !== avant) && LIEN.test(lien))) && UNITE.test(cle.slice(fin));
}

/** Le rang demandé : « 3 », « la deuxième », « ouvre le numéro 4 ». */
function rang(commande) {
  let choix = commande
    .replace(/^(ouvr(?:ir|ez|e)|affich(?:er|ez|e)|chois(?:ir|issez|is))/, "")
    .replace(/^(la|le|choix|numero|fiche)/, "")
    .replace(/^numero/, "");
  if (choix === "premiere") choix = "1";
  if (["seconde", "second", "2eme", "2ieme"].includes(choix)) choix = "2";
  const place = ORDRE.indexOf(choix);
  if (place >= 0) return place + 1;
  return /^\d{1,2}$/.test(choix) ? Number(choix) : null;
}

/** Les départements, dans l'ordre où le fichier les donne. */
export const departementsDe = (produits) => [...new Set(produits.map((p) => p.departement))];

/**
 * Prépare l'interprétation des commandes pour ces produits. La fonction rendue lit un texte
 * et dit quoi faire : `mur`, `retour`, `silence`, `bouger`, `choisir`, `groupe`, `vide` ou `inconnu`.
 * `dicte` : le texte vient du micro.
 */
export function creerCommandes(produits) {
  const departements = departementsDe(produits);
  const noms = produits.map((p) => normaliser(p.nom));
  /** Les autres façons d'écrire un nom : un sigle développé, par exemple. Plusieurs produits peuvent la partager. */
  const alias = new Map();
  produits.forEach((p, i) => {
    for (const autre of p.alias ?? []) {
      const cle = normaliser(autre);
      if (cle) alias.set(cle, [...(alias.get(cle) ?? []), i]);
    }
  });
  const connu = (cle) => noms.includes(cle) || alias.has(cle);
  const tous = produits.map((_, i) => i);
  const garder = (test) => tous.filter((i) => test(produits[i], i));
  const groupe = (ids, titre, plus = {}) => ({ action: "groupe", ids, titre, ...plus });

  return function interpreter(texte, { dicte = false } = {}) {
    const commande = normaliser(texte);
    if (!commande) return { action: "mur" };
    // Couper le micro à la voix passe avant tout, même avant un produit du même nom.
    if (dicte && SILENCE.test(commande)) return { action: "silence" };
    // Le nom exact d'un produit passe avant tout mot réservé : « Accueil », « Veille »…
    if (!noms.includes(commande)) {
      if (MUR.test(commande)) return { action: "mur" };
      if (SILENCE.test(commande)) return { action: "silence" };
      if (RETOUR.test(commande)) return { action: "retour" };
      if (SUIVANT.test(commande)) return { action: "bouger", sens: 1 };
      if (PRECEDENT.test(commande)) return { action: "bouger", sens: -1 };
    }
    // Un produit peut avoir un nombre pour nom : le nom exact passe avant le rang.
    const n = connu(commande) ? null : rang(commande);
    if (n !== null) return { action: "choisir", n };

    let cle = commande;
    if (!connu(cle)) cle = cle.replace(/(silvousplait|svp)$/, "").replace(VERBE, "");
    // « Le département Rivière » : même si un produit porte ce nom.
    const demande = !connu(cle) && DEPARTEMENT.test(cle);
    if (!connu(cle)) cle = cle.replace(OBJET, "");
    const annonce = cle !== commande;
    // Un article ne se retire que s'il est écrit à part : jamais le début d'un nom.
    if (!connu(cle)) {
      const article = cle.match(/^(les|le|la|du|un)(?=.)/)?.[1];
      if (article && new RegExp(`(^|\\s)${article}\\s`, "i").test(texte)) cle = cle.slice(article.length);
    }
    if (!cle) return { action: "vide" };
    const nomme = noms.includes(cle);
    const departement = (!nomme || demande) && departements.find((d) => normaliser(d) === cle);
    if (departement) return groupe(garder((p) => p.departement === departement), departement, { departement });
    if (!nomme) {
      if (MUR.test(cle)) return { action: "mur" };
      for (const [forme, titre, audiences] of PAR_AUDIENCE) {
        const vu = forme.exec(cle);
        if (vu && (!dicte || seul(cle, vu.index, vu.index + vu[0].length, annonce))) return groupe(garder((p) => audiences.includes(p.audience)), titre);
      }
      const phase = PAR_PHASE.findIndex((forme) => forme.test(cle));
      if (phase !== -1) return groupe(garder((p) => p.phase === phase), PHASES[phase]);
    }

    // Un alias écrit en entier désigne ses produits, et eux seuls. Sinon le nom exact
    // d'abord, puis ceux qui le contiennent.
    const ids =
      !nomme && alias.has(cle)
        ? alias.get(cle)
        : garder((_, i) => (nomme || cle.length > RESTE) && noms[i].includes(cle)).sort((a, b) => Number(noms[b] === cle) - Number(noms[a] === cle));
    if (ids.length) return groupe(ids, ids.length > 1 ? "Quel produit ouvrir\u00a0?" : "Fiche produit");
    // Une faute de frappe : le nom le plus proche, à confirmer.
    if (cle.length >= 4 && cle.length <= PLUS_LONG && noms.length) {
      const ecarts = noms.map((nom, i) =>
        Math.min(distance(cle, nom), ...(produits[i].alias ?? []).map((autre) => distance(cle, normaliser(autre)))),
      );
      const moindre = Math.min(...ecarts);
      if (moindre <= Math.min(3, Math.floor(cle.length / 4)))
        return groupe(garder((_, i) => ecarts[i] === moindre), "Vouliez-vous dire…", { confirmer: true });
    }
    return { action: "inconnu" };
  };
}
