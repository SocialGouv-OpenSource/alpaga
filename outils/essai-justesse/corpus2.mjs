// Le second corpus de l'essai de justesse, devant la même liste de 225 noms : d'autres noms,
// d'autres tournures. Les huit commandes de l'aide de la page (`exemples` de mur.js), cinq
// fois chacune, une par voix. Tout est inventé. Écrit avant sa première lecture.

import { normaliser } from "../../src-tauri/src/parc/commandes.js";
import { VOIX, produits } from "./corpus.mjs";

const nom = (n) => ({ nom: n });
const dep = (departement) => ({ departement });
const phase = (n) => ({ phase: n });
const MILLION = { audience: 4 };
const suivant = { action: "bouger", sens: 1 };
const precedent = { action: "bouger", sens: -1 };
const retour = { action: "retour" };
const mur = { action: "mur" };

const ORDRES = [
  // « Zoome sur … », avec des noms courants.
  ["Zoome sur Passerelle", nom("Passerelle")],
  ["Zoomer sur Papillon", nom("Papillon")],
  ["Zoome sur Cascade", nom("Cascade")],
  ["Zoomez sur Refuge", nom("Refuge")],
  ["Zoome sur Lanterne", nom("Lanterne")],
  // Le nom seul.
  ["Torrent", nom("Torrent")],
  ["Marmotte", nom("Marmotte")],
  ["Tournesol", nom("Tournesol")],
  ["Cabane", nom("Cabane")],
  ["Boussole", nom("Boussole")],
  // Un département.
  ["Montre le département Forêt", dep("Forêt")],
  ["Ouvre le département Montagne", dep("Montagne")],
  ["Rivière", dep("Rivière")],
  ["Affiche le domaine Littoral", dep("Littoral")],
  ["Cherche le département Grenier", dep("Grenier")],
  // « En cadrage », et les autres phases.
  ["En cadrage", phase(4)],
  ["Affiche les applications en cadrage", phase(4)],
  ["En construction", phase(2)],
  ["Montre les produits en maintenance", phase(1)],
  ["Les produits en sommeil", phase(5)],
  // « Plus d'un million d'utilisateurs ».
  ["Plus d’un million d’utilisateurs", MILLION],
  ["Affiche les produits à plus d’un million", MILLION],
  ["Les applications à plus d’un million d’utilisateurs", MILLION],
  ["Plus d’un million", MILLION],
  ["Plus de cent mille utilisateurs", { audience: [3, 4] }],
  // « Fiche suivante ».
  ["Fiche suivante", suivant],
  ["Choix suivant", suivant],
  ["Produit précédent", precedent],
  ["Le suivant", suivant],
  ["Page précédente", precedent],
  // « Dézoome ».
  ["Dézoome", retour],
  ["Dézoomez", retour],
  ["Fermez la fiche", retour],
  ["Revenir", retour],
  ["Dézoome", retour],
  // « Retour au mur ».
  ["Retour au mur", mur],
  ["Au mur", mur],
  ["Retour à la vue d’ensemble", mur],
  ["Dézoome complètement", mur],
  ["Tout afficher", mur],
];

const RARES = [
  "Téléphérique", "Coquelicot", "Salamandre", "Libellule", "Tambourin", "Guimbarde",
  "Cabestan", "Misaine", "Génépi", "Moraine", "Ragondin", "Bilboquet",
];
const FORMES = ["Zoomez sur ", "Affiche ", "Ouvre la fiche de ", "Trouve ", "Montrez-moi "];

const CONVERSATION = [
  "Ah bon ?",
  "Pas de souci.",
  "Une minute, s’il te plaît.",
  "C’est noté.",
  "Exactement.",
  "Bonne idée.",
  "À tout à l’heure.",
  "Tu m’entends ?",
  "Pourquoi pas.",
  "Ça marche.",
  "J’ai oublié mon badge dans la voiture.",
  "Le café est encore en panne, il faut appeler quelqu’un.",
  "On a reçu douze réponses sur les vingt attendues.",
  "Est-ce que tu as lu le compte rendu de mardi ?",
  "Il vaut mieux attendre la validation avant de commencer.",
  "Je vais ouvrir un peu, on étouffe dans cette salle.",
  "La prochaine fois, on fera plus court.",
  "Le stagiaire arrive lundi à neuf heures.",
  "On a encore changé de salle, c’est au troisième maintenant.",
  "Tu pourras me montrer la nouvelle version cet après-midi ?",
  "Montrez-lui où se trouve la photocopieuse.",
  "Je n’ai pas compris la dernière question.",
  "Il y avait des papillons partout dans le jardin.",
  "On cherche encore un volontaire pour prendre des notes.",
  "Le mur du fond doit être repeint cet été.",
  "Ils ont trouvé une solution, mais elle coûte cher.",
  "Retour de vacances difficile pour tout le monde.",
  "On passe au point suivant si vous êtes d’accord.",
  "Affichez les consignes près de la porte d’entrée.",
  "Je repasse te voir avant midi.",
  "Le département nous a envoyé un courrier hier.",
  "On était plus de cent à la réunion publique.",
  "Pense à prévenir l’accueil de leur arrivée.",
  "Il reste trois places pour la formation de janvier.",
  "Quelqu’un a laissé une lanterne allumée dans la cour.",
];

const voix = (i) => VOIX[i % VOIX.length];
export const phrases = [
  ...ORDRES.map(([texte, attendu], i) => ({ genre: "ordre", texte, attendu, voix: voix(i) })),
  ...RARES.flatMap((n, rang) =>
    VOIX.map((_, v) => ({ genre: "nom", texte: `${FORMES[(rang + v) % FORMES.length]}${n}`, attendu: { nom: n }, voix: voix(v) })),
  ),
  ...CONVERSATION.map((texte, i) => ({ genre: "conversation", texte, attendu: null, voix: voix(i) })),
];

// Aucun nom demandé n'est contenu dans un autre, ni n'en contient un.
const cles = produits.map((p) => normaliser(p.nom));
for (const { attendu } of phrases) {
  if (!attendu?.nom) continue;
  const cle = normaliser(attendu.nom);
  const voisin = cles.find((autre) => autre !== cle && (autre.includes(cle) || cle.includes(autre)));
  if (!cles.includes(cle) || voisin) throw new Error(`${attendu.nom} : absent, ou mêlé à ${voisin}`);
}
