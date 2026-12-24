// Parcours d'essai (branche jetable) : le temps que prennent les gestes demandés au système.
//
// Un tel geste arrête tout le parcours pendant qu'il tourne, et avec lui les serveurs inventés, qui
// sont dans le même programme : trop long ou trop fréquent, il fait croire que l'app ne répond plus.
// `chronometrer` les joue avant la compilation, sur la machine même, et arrête tout au-delà de leur
// limite. `surveiller` mesure les autres, ceux qui demandent l'app, pendant les sujets.

import { rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";

/** Le guet des fenêtres du trousseau en demande une liste à ce rythme, en ms. */
export const GUET = 700;
/** Un geste isolé, en ms. */
export const LIMITE = 5000;
/** Le suivi du Dock lit sa place et ses fenêtres deux fois par seconde. */
const SUIVI = 250;
const secondes = (ms) => `${(ms / 1000).toFixed(2)} s`;

/** Ce qui se joue sans l'app, et sa limite. Un geste absent de ce système est passé. */
function gestes(poste, travail) {
  const fichier = join(travail, "chrono.txt");
  writeFileSync(fichier, "rien");
  const limites = {
    // Le guet n'existe que sur Mac : il ne doit pas occuper plus de la moitié du temps.
    fenetres: [poste.provoquerUneDemande ? GUET / 2 : LIMITE],
    presentation: [SUIVI],
    dock: [SUIVI],
    fenetresDuDock: [SUIVI],
    souris: [LIMITE, "milieu"],
    bande: [2000],
    ecran: [LIMITE],
    clePresente: [LIMITE],
    proxyPose: [LIMITE],
    droits: [LIMITE, fichier],
  };
  return { fichier, joues: Object.entries(limites).filter(([nom]) => poste[nom]).map(([nom, [limite, ...args]]) => ({ nom, limite, jouer: () => poste[nom](...args) })) };
}

/** Trois fois chacun, et la durée du milieu : le premier appel, à froid, ne compte pas seul. Lève au-delà d'une limite. */
export async function chronometrer(poste, { travail, notes, fois = 3 }) {
  const { fichier, joues } = gestes(poste, travail);
  const trop = [];
  const dits = [];
  for (const { nom, limite, jouer } of joues) {
    const durees = [];
    for (let i = 0; i < fois; i++) {
      const debut = performance.now();
      await jouer();
      durees.push(performance.now() - debut);
    }
    const duree = durees.sort((a, b) => a - b)[Math.floor(fois / 2)];
    dits.push(`${nom} ${secondes(duree)}`);
    if (duree > limite) trop.push(`${nom} prend ${secondes(duree)}, pour ${secondes(limite)} au plus`);
  }
  rmSync(fichier);
  notes.dire(`Gestes du système : ${dits.join(" ; ")}`);
  if (trop.length) throw new Error(`un geste arrête le parcours trop longtemps (${trop.join(" ; ")}) : rien n'est compilé`);
}

/** Mesure chaque geste de ce poste, le temps qu'il arrête le parcours. Rend de quoi le dire à la fin. */
export function surveiller(poste) {
  const durees = new Map();
  for (const [nom, geste] of Object.entries(poste))
    if (typeof geste === "function")
      poste[nom] = (...args) => {
        const debut = performance.now();
        try {
          return geste(...args);
        } finally {
          const duree = performance.now() - debut;
          const { fois = 0, pire = 0 } = durees.get(nom) ?? {};
          durees.set(nom, { fois: fois + 1, pire: Math.max(pire, duree) });
        }
      };
  return ({ dire }) => {
    const [longs, trop] = [[...durees].sort(([, a], [, b]) => b.pire - a.pire), [...durees].filter(([, { pire }]) => pire > LIMITE)];
    dire(`Gestes du système les plus longs : ${longs.slice(0, 5).map(([nom, { fois, pire }]) => `${nom} ${secondes(pire)} au pire, ${fois} fois`).join(" ; ")}`);
    if (trop.length) dire(`::warning::Trop longs, au-delà de ${secondes(LIMITE)} : ${trop.map(([nom]) => nom).join(", ")}. Le parcours et ses serveurs s'arrêtent pendant ce temps : lire un échec avec prudence.`);
  };
}
