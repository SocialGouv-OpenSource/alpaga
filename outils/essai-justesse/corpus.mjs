// Le corpus de l'essai de justesse : une liste inventée de 225 noms, 40 ordres, 60 phrases sur
// 12 noms rares, 35 phrases de conversation. Tout est inventé. Écrit avant la première lecture.

import demonstration from "../../src-tauri/src/parc/demonstration.json" with { type: "json" };

/** Des noms communs, dont des voisins à l'oreille des noms rares et de ceux de la démonstration. */
const INVENTES = {
  Forêt: `Fougère, Mousse, Bruyère, Futaie, Taillis, Clairon, Lisier, Bourgeon, Écureuil, Hérisson, Blaireau, Chevreuil,
    Bolet, Girolle, Morille, Chanterelle, Champignon, Cépage, Sapinière, Pinède, Chênaie, Hêtraie, Tilleul, Érable,
    Noisetier, Bouleau, Fourmilière, Terrier, Tanière, Fagot, Engoulevent, Pivert`,
  Rivière: `Palet, Galette, Galop, Quai, Guêpe, Geai, Ruisseau, Torrent, Cascade, Roseau, Roselière, Libellule, Truite,
    Brochet, Goujon, Moulinet, Radeau, Péniche, Barque, Aviron, Confluent, Estuaire, Alluvion, Gravier, Sablière, Castor,
    Loutre, Ragondin, Têtard, Grenouille, Salamandre, Nénette`,
  Montagne: `Refrain, Alpage, Bouquetin, Marmotte, Moraine, Névé, Glacier, Crevasse, Éboulis, Piolet, Cordée, Rappel,
    Bivouac, Cabane, Chalet, Carène, Crinière, Primevère, Gentiane, Génépi, Arnica, Aiguille, Arête, Corniche, Combe,
    Alcôve, Ravin, Vallon, Édredon, Raquette, Luge, Traîneau`,
  Littoral: `Digue, Lune, Brume, Marais, Marelle, Bigarreau, Coquille, Coquetier, Bouton, Mouton, Goéland, Mouette,
    Cormoran, Pélican, Oursin, Homard, Langouste, Crevette, Palourde, Praire, Couteau, Amphore, Phare, Balise, Bouée,
    Ancre, Cabestan, Hauban, Misaine, Goélette, Récif, Lagon, Zostère, Tamaris, Tamarin, Varech`,
  Prairie: `Coquelet, Épouvante, Roche, Cruche, Bûche, Moule, Meuleuse, Bleuet, Marguerite, Pâquerette, Luzerne, Trèfle,
    Sarrasin, Tournesol, Épeautre, Avoine, Brouette, Râteau, Faucille, Sauterelle, Criquet, Coccinelle, Papillon,
    Alouette, Perdrix, Caille, Grillon, Grange, Étable, Abreuvoir, Ornière, Bocage`,
  Grenier: `Galuchat, Galoche, Paravent, Malle, Lanterne, Boussole, Sablier, Encrier, Buvard, Parchemin, Grelot,
    Tambourin, Ocarina, Guimbarde, Toupie, Bilboquet, Marionnette, Dentelle, Ruban, Velours, Camée, Théière, Soupière,
    Bougeoir, Chandelier, Tabouret, Commode, Édredon bleu, Coffret`,
};

const demo = demonstration.produits;
const pris = new Set(demo.map((p) => p.nom));
const inventes = Object.entries(INVENTES).flatMap(([departement, noms]) =>
  noms.split(",").map((nom, i) => ({ nom: nom.trim(), departement, phase: i % 7, audience: (i * 3) % 7 })),
);
export const produits = [...demo, ...inventes];

for (const { nom } of inventes) {
  if (pris.has(nom)) throw new Error(`nom en double : ${nom}`);
  pris.add(nom);
}
if (produits.length !== 225) throw new Error(`${produits.length} produits au lieu de 225`);

/** Quatre voix de France et une du Canada, dans l'ordre où les phrases les prennent. */
export const VOIX = ["Thomas", "Jacques", "Amélie", "Flo (French (France))", "Eddy (French (France))"];

/** Ce qu'on attend : une forme de `Commande`, ou le nom d'un produit. */
const dep = (departement) => ({ departement });
const phase = (n) => ({ phase: n });
const MILLION = { audience: 4 };
const suivant = { action: "bouger", sens: 1 };
const precedent = { action: "bouger", sens: -1 };
const retour = { action: "retour" };
const mur = { action: "mur" };

/** Les cinq ordres de l'aide qui ne nomment aucun produit, huit fois chacun. */
const ORDRES = [
  ["Littoral", dep("Littoral")],
  ["Le département Rivière", dep("Rivière")],
  ["Montre-moi le département Montagne", dep("Montagne")],
  ["Affiche la Prairie", dep("Prairie")],
  ["Ouvre le domaine Forêt", dep("Forêt")],
  ["Montagne", dep("Montagne")],
  ["Affiche le département Littoral", dep("Littoral")],
  ["Voir le département Prairie", dep("Prairie")],

  ["En cadrage", phase(4)],
  ["Montre-moi les produits en cadrage", phase(4)],
  ["En sommeil", phase(5)],
  ["Affiche les produits en développement", phase(2)],
  ["Plus d’un million d’utilisateurs", MILLION],
  ["Montre les produits à plus d’un million d’utilisateurs", MILLION],
  ["Maintenance", phase(1)],
  ["En cours de transfert", phase(6)],

  ["Fiche suivante", suivant],
  ["Produit suivant", suivant],
  ["Fiche suivante", suivant],
  ["Suivant", suivant],
  ["Fiche précédente", precedent],
  ["La suivante", suivant],
  ["Page suivante", suivant],
  ["Précédent", precedent],

  ["Dézoome", retour],
  ["Dézoomer", retour],
  ["Dézoome", retour],
  ["Retour", retour],
  ["Dézoome", retour],
  ["Reviens", retour],
  ["Fermer la fiche", retour],
  ["Retour en arrière", retour],

  ["Retour au mur", mur],
  ["Retour au mur", mur],
  ["Revenir au mur", mur],
  ["Retour au mur", mur],
  ["Retour à l’accueil", mur],
  ["Vue d’ensemble", mur],
  ["Tous les produits", mur],
  ["Affiche tout", mur],
];

const RARES = [
  "Bigorneau", "Nénuphar", "Belvédère", "Edelweiss", "Gué", "Cairn",
  "Champignonnière", "Sémaphore", "Zostère", "Tamaris", "Galuchat", "Engoulevent",
];
const FORMES = ["Zoome sur ", "Ouvre ", "", "Montre-moi ", "Cherche "];

const CONVERSATION = [
  "D’accord.",
  "Oui, bien sûr.",
  "Attends, je regarde.",
  "Tu veux un café ?",
  "Non, pas du tout.",
  "Merci beaucoup.",
  "C’est parti.",
  "On y va ?",
  "Je ne sais pas.",
  "Très bien.",
  "On se retrouve à quatorze heures pour le point.",
  "Je te rappelle dans cinq minutes.",
  "Il faudrait qu’on ouvre le dossier ensemble la semaine prochaine.",
  "Est-ce que quelqu’un a des nouvelles du prestataire ?",
  "La réunion de demain est décalée à jeudi matin.",
  "J’ai vu un phare pendant les vacances, c’était magnifique.",
  "Il faut penser à fermer la fenêtre avant de partir.",
  "On avait dit qu’on commencerait par le budget.",
  "Le train de dix-huit heures est supprimé.",
  "Tu peux me montrer comment tu as fait hier ?",
  "Ça fait trois fois qu’on repousse cette décision.",
  "La suite, on la verra après le déjeuner.",
  "Je cherche mes clés depuis ce matin.",
  "Il y a beaucoup de brume sur la route aujourd’hui.",
  "Personne n’a encore répondu au questionnaire.",
  "On pourrait afficher le planning dans le couloir.",
  "Elle revient de congé lundi prochain.",
  "Ouvrez la porte, s’il vous plaît, il fait très chaud ici.",
  "Je préfère qu’on en parle de vive voix.",
  "Le projet avance bien, mais il manque deux personnes.",
  "Vous avez pensé à réserver la salle du deuxième étage ?",
  "Tout le monde est d’accord avec cette proposition ?",
  "Au mur, il y a encore l’ancienne affiche.",
  "La fiche de paie est arrivée ce matin.",
  "On fera le bilan à la fin du mois.",
];

const voix = (i) => VOIX[i % VOIX.length];
export const phrases = [
  ...ORDRES.map(([texte, attendu], i) => ({ genre: "ordre", texte, attendu, voix: voix(i) })),
  // Chaque nom une fois par voix ; la forme tourne avec le nom et la voix.
  ...RARES.flatMap((nom, n) =>
    VOIX.map((_, v) => ({ genre: "nom", texte: `${FORMES[(n + v) % FORMES.length]}${nom}`, attendu: { nom }, voix: voix(v) })),
  ),
  ...CONVERSATION.map((texte, i) => ({ genre: "conversation", texte, attendu: null, voix: voix(i) })),
];
