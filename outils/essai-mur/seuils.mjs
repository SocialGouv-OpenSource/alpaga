// Essai du mur au lancement (branche jetable) : les seuils, écrits avant tout lancement.
// À part du pilote : ils se jouent sur des relevés inventés (`seuils.test.mjs`).

/** Temps laissé au mur pour venir, depuis le départ de l'app. */
export const VENIR = 60;
/** Temps laissé à Échap pour agir. */
export const SORTIR = 5;
/** Sans la clé, on regarde trois fois le temps que le mur a mis à venir, et une minute au moins. */
export const guetter = (venu) => Math.max(60, Math.ceil(venu * 3));

const memes = (a, b) => !!a && !!b && a.every((bord, i) => bord === b[i]);
const tous = (etat, qui) => etat.dessus?.length === 3 && etat.dessus.every((dessus) => dessus === qui);

/** Avant l'app : sans barre des tâches à couvrir, l'essai ne prouverait rien. La faute est à la machine. */
export const machine = (etat) => ({
  "la machine a une barre des tâches, et rien dessus": tous(etat, "barre"),
  "l'écran se mesure": !!etat.ecran,
});

/** Le mur est venu : les quatre à la fois, dans un seul relevé. */
export const venu = (etat) => ({
  "la fenêtre est montrée": etat.visible === true,
  "elle est devant": etat.devant === true,
  "elle a exactement la place de l'écran": memes(etat.cadre, etat.ecran),
  "elle couvre la barre des tâches": tous(etat, "app"),
});

/**
 * Tout est venu, sauf le premier plan : Windows le refuse souvent à un programme lancé en fond. Ce n'est
 * pas un échec du mur. Mais Échap ne partirait pas dans l'app : il reste non prouvé.
 */
export const premierPlanSeul = (seuils) => manques(seuils).join() === "elle est devant";

/** Après Échap : une fenêtre ordinaire, toujours là. */
export const sorti = (etat) => ({
  "la fenêtre est toujours montrée": etat.visible === true,
  "elle n'a plus la place de l'écran": !!etat.cadre && !memes(etat.cadre, etat.ecran),
  "la barre des tâches est revenue": tous(etat, "barre"),
});

const LANCEMENT = /demandé au lancement|ouvert au lancement|plein écran proposé|plein écran pour l'onglet/;
/** Sans la clé, à chaque relevé : lancée avec la session, l'app garde sa fenêtre cachée. */
export const rien = (etat, journal) => ({
  "la fenêtre reste cachée": etat.visible === false,
  "la barre des tâches reste à elle": tous(etat, "barre"),
  "le journal ne parle d'aucune ouverture": !LANCEMENT.test(journal),
});

export const tenus = (seuils) => Object.values(seuils).every(Boolean);
export const manques = (seuils) => Object.keys(seuils).filter((nom) => !seuils[nom]);
