// Le PARC : découpe le son du micro en phrases, à la première pause. Module pur : il
// s'essaie sans micro (`src/parc/phrases.test.ts`).

/** Le moteur de reconnaissance lit du mono, 16 kHz, 16 bits. */
export const CADENCE = 16000;
/** Silence qui termine une phrase, et durée la plus longue d'une phrase, en secondes. */
export const PAUSE = 0.64;
export const PHRASE_MAX = 10;
/** Ce qu'on garde d'avant le premier mot : le début des mots courts. */
const AVANT = 0.33;
/** Moins de voix que cela est un bruit. */
const VOIX_MIN = 0.12;

/** Ramène des blocs à 16 kHz, 16 bits. */
export function convertir(blocs, cadence) {
  const longueur = blocs.reduce((n, bloc) => n + bloc.length, 0);
  const entree = new Float32Array(longueur);
  let place = 0;
  for (const bloc of blocs) {
    entree.set(bloc, place);
    place += bloc.length;
  }
  const pas = cadence / CADENCE;
  const sortie = new Int16Array(Math.floor(longueur / pas));
  for (let i = 0; i < sortie.length; i++) {
    const [a, b] = [Math.floor(i * pas), Math.max(Math.floor(i * pas) + 1, Math.floor((i + 1) * pas))];
    let somme = 0;
    for (let j = a; j < b; j++) somme += entree[j];
    sortie[i] = Math.round(32767 * Math.max(-1, Math.min(1, somme / (b - a))));
  }
  return sortie;
}

export class Phrases {
  constructor(cadence, recevoir) {
    this.cadence = cadence;
    this.recevoir = recevoir;
    this.bruit = 0.0025;
    this.avant = [];
    this.vider();
  }
  vider() {
    this.blocs = [];
    this.voix = 0;
    this.calme = 0;
    this.commencee = false;
  }
  /** Reçoit un bloc de son ; rend son niveau. */
  pousser(bloc) {
    const duree = bloc.length / this.cadence;
    let somme = 0;
    for (const x of bloc) somme += x * x;
    const niveau = Math.sqrt(somme / bloc.length);
    const seuil = Math.max(0.006, Math.min(0.035, this.bruit * 3.1)) * (this.commencee ? 0.7 : 1);
    const fort = niveau > seuil;
    if (!this.commencee) {
      this.avant.push(bloc);
      while (this.avant.length * duree > AVANT) this.avant.shift();
      if (!fort) {
        this.bruit = this.bruit * 0.96 + niveau * 0.04;
        return niveau;
      }
      this.blocs = this.avant;
      this.avant = [];
      this.commencee = true;
    } else this.blocs.push(bloc);
    if (fort) {
      this.voix += duree;
      this.calme = 0;
    } else this.calme += duree;
    if (this.calme > PAUSE || this.blocs.length * duree >= PHRASE_MAX) {
      const [blocs, assez] = [this.blocs, this.voix >= VOIX_MIN];
      this.vider();
      if (assez) this.recevoir(convertir(blocs, this.cadence));
    }
    return niveau;
  }
}
