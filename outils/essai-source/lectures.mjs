// Parcours d'essai (branche jetable) : lire ce que montrent le chat et l'onglet.
//
// Une page neuve, ou occupée, peut ne rien répondre à la première demande. Une lecture seule dirait
// alors « absent » à tort, et l'essai accuserait la coque. Ici, toute lecture attend et réessaie ; et
// une absence ne se croit que si autre chose se lit au même moment. `regles.essai.mjs` refuse les
// autres lectures : les noms de la liste ci-dessous n'ont le droit de paraître que dans ce fichier.

import { attendre as attendreAuPas, dormir, propre } from "./commun.mjs";

/** Les lectures brutes d'un poste. */
export const BRUTES = ["textes", "voit", "ecrit", "mesures"];

const tient = (lu, attendu) => [attendu].flat().every((un) => (un instanceof RegExp ? un.test(lu) : lu.includes(un)));
/** Combien de lectures de suite sans un bouton disent qu'il n'est plus là. */
const DE_SUITE = 3;

/** `pas` : le temps entre deux lectures, en ms. */
export function lectures(poste, { pas = 400 } = {}) {
  const attendre = (essai, secondes) => attendreAuPas(essai, secondes, pas);
  const lit = async () => propre(await poste.textes());
  // Windows cherche une page fermée pendant 40 s : ici, on demande d'abord si elle est ouverte.
  const present = async (vue, nom, genre) => (!poste.page || (await poste.page(vue, true))) && poste.voit(vue, nom, genre);
  const lectures = {
    /** Ce qui se lit, dès que tout ceci s'y trouve ; sinon, `null`. */
    montre: (attendu, secondes = 25) =>
      attendre(async () => {
        const lu = await lit();
        return tient(lu, attendu) && lu;
      }, secondes),
    /** Ce que cette expression trouve dans la page ; sinon, `null`. */
    trouve: (expression, secondes = 30, bon = () => true) =>
      attendre(async () => {
        const lu = expression.exec(await lit());
        return lu && bon(lu) && lu;
      }, secondes),
    /** Une même lecture montre `avec`, et pas `absent`. */
    cache: (absent, { avec, secondes = 25 }) =>
      attendre(async () => {
        const lu = await lit();
        return tient(lu, avec) && !tient(lu, absent) && lu;
      }, secondes),
    /** Pendant tout ce temps, `absent` ne paraît pas, et la page se lisait : `avec` y était. */
    async jamais(absent, { avec, secondes }) {
      const fin = Date.now() + secondes * 1000;
      let lue = false;
      while (Date.now() < fin) {
        const lu = await lit().catch(() => "");
        if (tient(lu, absent)) return false;
        lue ||= tient(lu, avec);
        await dormir(pas);
      }
      return lue || Boolean(await lectures.cache(absent, { avec, secondes: 5 }));
    },
    /** Ce bouton, ou ce champ, est là. */
    la: (vue, nom, { genre, secondes = 25 } = {}) => attendre(() => present(vue, nom, genre), secondes),
    /** Le premier de ces boutons qui paraît dans cette vue : son nom. */
    lequel: (vue, noms, secondes = 25) =>
      attendre(async () => {
        for (const nom of noms) if (await present(vue, nom)) return nom;
        return null;
      }, secondes),
    /** Ce bouton n'est plus là, plusieurs lectures de suite. Une vue fermée ne répond plus : il n'y est plus. */
    async partie(vue, nom, secondes = 15) {
      const fin = Date.now() + secondes * 1000;
      for (let absences = 0; ; ) {
        absences = (await present(vue, nom).catch(() => false)) ? 0 : absences + 1;
        if (absences >= DE_SUITE) return true;
        if (Date.now() > fin) return false;
        await dormir(pas);
      }
    },
    /** Ce champ de l'onglet porte ce texte. */
    porte: (champ, voulu, secondes = 5) => attendre(async () => (await poste.ecrit(champ)) === voulu, secondes),
    /** Les tailles et les places, dès qu'elles sont bonnes ; sinon, les dernières lues. */
    async mesurees(onglet, bouton, bon, secondes = 20) {
      let dernieres = null;
      const voulues = await attendre(async () => {
        const lues = await poste.mesures(onglet, bouton);
        dernieres = lues;
        return bon(lues) && lues;
      }, secondes);
      if (!dernieres) throw new Error("les tailles et les places ne se lisent pas");
      return voulues || dernieres;
    },
    /** Pour dire où on en est, après un échec. */
    enCeMoment: async () => (await attendre(lit, 5)) ?? "illisible",
  };
  return lectures;
}
