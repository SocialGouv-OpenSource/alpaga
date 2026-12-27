// Quand relire les produits sans qu'on le demande : seulement tant que la page est sous les yeux
// de quelqu'un, et de moins en moins souvent quand la source ne répond pas.

const MINUTE = 60_000;
/** L'attente après une lecture réussie, puis après un, deux, trois échecs de suite ou plus. */
const ATTENTES = [5, 10, 20, 30].map((n) => n * MINUTE);

/**
 * `relire` demande une lecture ; celui qui la demande le dit par `partie`, et sa fin par `finie`.
 * Avant la première lecture finie, aucun minuteur : une page sans source n'en a donc jamais.
 */
export function creerRelecture(relire) {
  let vue = false;
  let echecs = 0;
  /** Fin de la dernière lecture, réussie ou non ; `null` : aucune, ou une est en cours. */
  let fin = null;
  let minuteur = 0;
  /** Plus rien ne part seul, jusqu'à la prochaine lecture demandée. */
  let suspendue = false;

  /** Attend ce qu'il reste de `attente` depuis la dernière lecture. */
  function armer(attente) {
    clearTimeout(minuteur);
    if (vue && fin !== null && !suspendue) minuteur = setTimeout(relire, Math.max(0, fin + attente - Date.now()));
  }
  return {
    /** La page est-elle regardée ? Au retour, une lecture de plus de 5 min est refaite, même après un échec. */
    regarder(oui) {
      if (oui === vue) return;
      vue = oui;
      const vieille = fin !== null && Date.now() - fin > ATTENTES[0];
      armer(vieille ? 0 : ATTENTES[Math.min(echecs, ATTENTES.length - 1)]);
    },
    /** `demandee` : la personne l'a voulue. Les échecs d'avant ne comptent plus. */
    partie(demandee) {
      if (demandee) echecs = 0;
      suspendue = false;
      fin = null;
      clearTimeout(minuteur);
    },
    /** Rend vrai pour un premier échec : le seul à annoncer. */
    finie(reussie) {
      echecs = reussie ? 0 : echecs + 1;
      suspendue = false;
      fin = Date.now();
      armer(ATTENTES[Math.min(echecs, ATTENTES.length - 1)]);
      return echecs === 1;
    },
    /** Relire ferait revenir une demande du système, un trousseau verrouillé par exemple : à la personne de le vouloir. */
    suspendre() {
      suspendue = true;
      clearTimeout(minuteur);
    },
  };
}
