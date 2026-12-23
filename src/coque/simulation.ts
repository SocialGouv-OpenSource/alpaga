// La barre d'onglets simulée dans le navigateur (`?onglets`), sans moteur. Pour les
// maquettes, les captures et les essais au clavier. L'état évolue par les mêmes règles que
// celui du moteur (`onglets.ts`) : la barre essayée est la vraie.
//
// Le scénario se choisit dans l'adresse : `?onglets=studio` (ou `?onglets` seul), `epingle`,
// `seances`, `cinq`, `douze`, `attention`, `alerte`, `tableau`, `deux`, `refus`. Aucun nom réel : tout est inventé.

import {
  CHAT,
  type EtatCoque,
  type EtatOnglet,
  ONGLET_CHAT,
  SANS_SUITE,
  type Suite,
  apresActivation,
  apresEpingle,
  apresFermeture,
  apresFin,
  apresOuverture,
  ongletDuRang,
} from "./onglets";

export const SCENARIOS = ["studio", "epingle", "seances", "cinq", "douze", "attention", "alerte", "tableau", "echec", "deux", "refus"] as const;
export type Scenario = (typeof SCENARIOS)[number];

/** Le scénario que l'adresse demande ; « studio » pour `?onglets` seul ou un nom inconnu. */
export function scenarioDe(recherche: string): Scenario | null {
  const params = new URLSearchParams(recherche);
  if (!params.has("onglets")) return null;
  const demande = params.get("onglets") ?? "";
  return (SCENARIOS as readonly string[]).includes(demande) ? (demande as Scenario) : "studio";
}

const SANS_SEANCE: EtatOnglet["vide"] = { phrase: "Aucune séance en cours.", actions: [] };
const DEUX_SEANCES: EtatOnglet["vide"] = {
  phrase: "Aucune séance ouverte. Deux séances sont prêtes.",
  actions: [
    { id: "ouvrir:budget", libelle: "Ouvrir la séance Budget 2027" },
    { id: "ouvrir:accueil", libelle: "Ouvrir la séance Accueil des arrivants" },
  ],
};

/** Un onglet occupé, inventé pour l'essai : un studio d'enregistrement, pendant une séance. */
export const STUDIO_EN_COURS: EtatOnglet = {
  id: "studio",
  integration: "studio",
  titre: "Studio",
  icone: "video",
  etat: "occupe",
  detail: "en cours, micro ouvert",
  pastille: 0,
  epingle: false,
  epinglable: true,
  fermable: true,
  fermeture: "et arrêter",
  apresFermeture: "enregistrement arrêté",
  alerte: null,
  vide: null,
};

/** L'onglet d'un appel en cours, pour essayer le bouton d'appel du canal (`src/visio`). */
export const APPEL_EN_COURS: EtatOnglet = {
  ...STUDIO_EN_COURS,
  id: "visio",
  integration: "visio",
  titre: "Appel",
  fermeture: "et raccrocher",
  apresFermeture: "appel raccroché",
};

/** Le même que le studio, épinglé, sans séance : aucune page chargée. */
export function studioVide(vide: EtatOnglet["vide"] = SANS_SEANCE): EtatOnglet {
  return { ...STUDIO_EN_COURS, etat: "vide", detail: null, epingle: true, fermeture: null, apresFermeture: null, vide };
}

/** L'onglet d'une intégration qui s'ouvre seule, tel qu'il arrive quand on coche sa case : vide, prêt à ouvrir. */
export const TABLEAU_VIDE: EtatOnglet = {
  id: "tableau",
  integration: "tableau",
  titre: "Tableau",
  icone: "grille",
  etat: "vide",
  detail: null,
  pastille: 0,
  epingle: false,
  epinglable: true,
  fermable: true,
  fermeture: null,
  apresFermeture: null,
  alerte: null,
  vide: { phrase: "Le tableau n’est pas ouvert.", actions: [{ id: "ouvrir", libelle: "Ouvrir le tableau" }] },
};
export const TABLEAU_OUVERT: EtatOnglet = { ...TABLEAU_VIDE, etat: "actif", vide: null };

/** Un onglet d'une seconde intégration, inventée elle aussi : un bloc-notes. */
export function notes(rang: number, titre: string, plus: Partial<EtatOnglet> = {}): EtatOnglet {
  return {
    id: `notes-${rang}`,
    integration: "notes",
    titre,
    icone: "note",
    etat: "actif",
    detail: null,
    pastille: 0,
    epingle: false,
    epinglable: true,
    fermable: true,
    fermeture: null,
    apresFermeture: null,
    alerte: null,
    vide: null,
    ...plus,
  };
}

const TITRES = [
  "Notes de la réunion d’équipe du lundi",
  "Compte rendu du comité de pilotage",
  "Liste des tâches",
  "Brouillon de la note au cabinet",
  "Ordre du jour",
  "Questions pour le prochain point",
  "Idées",
  "Suivi des demandes des agents du service",
  "Glossaire",
  "Planning des congés",
  "Mémo",
];

/** L'état de départ de chaque scénario. */
export function depart(scenario: Scenario): EtatCoque {
  const avec = (autres: EtatOnglet[], actif: string): EtatCoque => ({ onglets: [ONGLET_CHAT, ...autres], actif });
  switch (scenario) {
    case "studio":
    case "alerte":
    case "attention":
      return avec([STUDIO_EN_COURS], "studio");
    case "epingle":
      return avec([studioVide()], "studio");
    case "seances":
      return avec([studioVide(DEUX_SEANCES)], "studio");
    case "cinq":
      return avec(
        [
          { ...STUDIO_EN_COURS, epingle: true },
          notes(1, TITRES[0], { epingle: true }),
          notes(2, TITRES[1], { pastille: 3 }),
          notes(3, TITRES[2]),
        ],
        "studio",
      );
    case "douze":
      return avec([STUDIO_EN_COURS, ...TITRES.slice(0, 10).map((titre, rang) => notes(rang + 1, titre))], "notes-4");
    case "tableau":
      return avec([TABLEAU_VIDE], CHAT);
    case "echec":
      return avec([{ ...TABLEAU_VIDE, echec: "L’onglet ne s’est pas ouvert\u00a0: il demande une version plus récente." }], "tableau");
    case "deux":
      return avec([STUDIO_EN_COURS, TABLEAU_OUVERT], "tableau");
    case "refus":
      return avec([APPEL_EN_COURS], CHAT);
  }
}

/** Ce que la simulation sait faire de plus que le moteur de la barre : ce que la page d'un onglet ferait. */
export interface Simulation {
  etat(): EtatCoque;
  suivre(recevoir: (etat: EtatCoque) => void): () => void;
  activer(id: string): void;
  fermer(id: string): void;
  epingler(id: string, epingle: boolean): void;
  agir(id: string, action: string): Promise<Suite>;
  /** La page de l'onglet finit d'elle-même. */
  finir(id: string): void;
  /** ⌃Tab et ⌃⇧Tab : l'onglet suivant, ou le précédent. */
  tourner(sens: 1 | -1): void;
  /** ⌘1 à ⌘9. */
  allerAu(rang: number): void;
  /** Le chat demande l'attention (rappel, information, vérification d'un appareil). */
  demander(): void;
  attention(recevoir: () => void): () => void;
  /** La page de l'onglet rend le focus à la barre : Maj+Tab à son début, Tab à sa fin. */
  rendre(bout: "debut" | "fin"): void;
  retour(recevoir: (bout: "debut" | "fin") => void): () => void;
}

export function creerSimulation(scenario: Scenario): Simulation {
  let etat = depart(scenario);
  const suivis = new Set<(etat: EtatCoque) => void>();
  const attentifs = new Set<() => void>();
  const retours = new Set<(bout: "debut" | "fin") => void>();
  const dire = (next: EtatCoque) => {
    if (next === etat) return;
    etat = next;
    suivis.forEach((recevoir) => recevoir(etat));
  };
  const abonner = <T>(liste: Set<T>, recevoir: T) => {
    liste.add(recevoir);
    return () => void liste.delete(recevoir);
  };
  const simulation: Simulation = {
    etat: () => etat,
    suivre: (recevoir) => abonner(suivis, recevoir),
    activer: (id) => dire(apresActivation(etat, id)),
    fermer: (id) => dire(apresFermeture(etat, id)),
    epingler: (id, epingle) => dire(apresEpingle(etat, id, epingle)),
    agir(_id, action) {
      // Comme le moteur : avant d'entrer, dire ce qui manquera.
      if (action === "ouvrir:accueil") {
        return Promise.resolve({
          phrase: "2 pistes sont illisibles\u00a0: vous ne les entendrez pas.",
          actions: [
            { id: "entrer:accueil", libelle: "Ouvrir quand même" },
            { id: "renoncer", libelle: "Ne pas ouvrir" },
          ],
        });
      }
      if (action === "ouvrir") {
        const ouvert = apresOuverture(etat, TABLEAU_OUVERT);
        if (ouvert) dire(ouvert);
      }
      if (action.startsWith("ouvrir:") || action.startsWith("entrer:")) {
        const ouvert = apresOuverture(etat, { ...STUDIO_EN_COURS, detail: "en préparation" });
        if (ouvert) dire(ouvert);
      }
      return Promise.resolve(SANS_SUITE);
    },
    finir: (id) => dire(apresFin(etat, id, SANS_SEANCE)),
    tourner(sens) {
      const index = etat.onglets.findIndex((o) => o.id === etat.actif);
      const count = etat.onglets.length;
      if (count) simulation.activer(etat.onglets[(index + sens + count) % count].id);
    },
    allerAu(rang) {
      const onglet = ongletDuRang(etat, rang);
      if (onglet) simulation.activer(onglet.id);
    },
    demander: () => attentifs.forEach((recevoir) => recevoir()),
    attention: (recevoir) => abonner(attentifs, recevoir),
    rendre: (bout) => retours.forEach((recevoir) => recevoir(bout)),
    retour: (recevoir) => abonner(retours, recevoir),
  };
  // Ce que le scénario fait arriver tout seul, une fois la barre montée.
  if (scenario === "attention") window.setTimeout(() => simulation.demander(), 400);
  if (scenario === "alerte") {
    window.setTimeout(() => {
      const alerte = "une piste muette";
      const detail = "en cours, micro ouvert, une piste muette";
      dire({ ...etat, onglets: etat.onglets.map((o) => (o.id === "studio" ? { ...o, alerte, detail } : o)) });
    }, 400);
  }
  return simulation;
}
