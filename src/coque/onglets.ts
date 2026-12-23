// L'état des onglets et ce que la barre en calcule, à part
// de son affichage. Le moteur tient l'état (`src-tauri/src/coque.rs`) et le renvoie entier
// à chaque changement ; la simulation du navigateur le fait évoluer par les fonctions d'ici.

/** Une action de l'état vide d'un onglet. */
export interface ActionVide {
  id: string;
  libelle: string;
}

export interface EtatOnglet {
  /** Stable ; « chat » pour le chat. */
  id: string;
  /** Clé de la déclaration : « chat », « notes ». */
  integration: string;
  /** Texte du moteur, jamais de la page de l'intégration. */
  titre: string;
  /** Nom dans le jeu de l'app : « message », « video ». */
  icone: string;
  /** Vide : pas de page chargée, la barre dessine l'état vide. Occupé : fermer entraîne quelque chose. */
  etat: "vide" | "actif" | "occupe";
  /** L'état dit en mots : « en cours, micro ouvert ». */
  detail: string | null;
  /** 0 : rien. Celle du chat, c'est la barre qui la calcule. */
  pastille: number;
  epingle: boolean;
  epinglable: boolean;
  /** Faux pour le chat. */
  fermable: boolean;
  /** Ce que fermer entraîne, pour le nom du bouton : « et arrêter ». */
  fermeture: string | null;
  /** La même chose une fois faite, pour l'annonce : « enregistrement arrêté ». */
  apresFermeture: string | null;
  /** Ce qui ne va pas dans l'onglet, à dire une fois : « une piste muette ». */
  alerte: string | null;
  vide: { phrase: string; actions: ActionVide[] } | null;
  /** Pourquoi sa page ne s'est pas ouverte, la dernière fois. */
  echec?: string | null;
}

export interface EtatCoque {
  /** Vide : pas de barre. Sinon le chat d'abord, puis les autres dans leur ordre d'arrivée. */
  onglets: EtatOnglet[];
  actif: string;
  /** L'onglet devant a tout l'écran : sa page passe par-dessus la barre. */
  pleinEcran?: boolean;
}

export const CHAT = "chat";

export const SANS_ONGLET: EtatCoque = { onglets: [], actif: CHAT };

/** L'onglet du chat : le premier, jamais déplacé, sans fermeture ni épingle. */
export const ONGLET_CHAT: EtatOnglet = {
  id: CHAT,
  integration: CHAT,
  titre: "Chat",
  icone: "message",
  etat: "actif",
  detail: null,
  pastille: 0,
  epingle: false,
  epinglable: false,
  fermable: false,
  fermeture: null,
  apresFermeture: null,
  alerte: null,
  vide: null,
};

/** Ce que répond une action de l'état vide : rien, ou une question à poser avant d'aller plus loin. */
export interface Suite {
  phrase: string | null;
  actions: ActionVide[];
}

export const SANS_SUITE: Suite = { phrase: null, actions: [] };

// ------------------------------------------------------------------ lecture

/** La barre existe si, et seulement si, il y a un onglet autre que le chat. */
export const barreVisible = (etat: EtatCoque) => etat.onglets.some((o) => o.id !== CHAT);

/** L'onglet devant ; le chat si l'état n'en nomme pas d'autre qui existe. */
export function ongletActif(etat: EtatCoque): EtatOnglet {
  return etat.onglets.find((o) => o.id === etat.actif) ?? etat.onglets.find((o) => o.id === CHAT) ?? ONGLET_CHAT;
}

/** Un autre onglet que le chat est devant : le chat n'est plus sous les yeux. */
export const chatRecouvert = (etat: EtatCoque) => barreVisible(etat) && ongletActif(etat).id !== CHAT;

/** La page de cet onglet est une vue du moteur, hors de la page du chat. */
export const aUneVue = (onglet: EtatOnglet) => onglet.id !== CHAT && onglet.etat !== "vide";

/** L'onglet que ⌘1 à ⌘9 désignent (Ctrl sous Windows) : le n-ième, dans l'ordre de la barre. */
export const ongletDuRang = (etat: EtatCoque, rang: number): EtatOnglet | null => etat.onglets[rang - 1] ?? null;

// -------------------------------------------------------------- noms dits

/** Ce que la pastille montre : le compte, plafonné. */
export function pastille(compte: number): string | null {
  if (compte <= 0) return null;
  return compte > 99 ? "99+" : String(compte);
}

/** La marque d'attention du chat, dite en mots : distincte de la pastille des non-lus. */
export const ATTENTION = "une demande vous attend";

/** Nom de l'onglet du chat pour un lecteur d'écran : pastille et marque y sont dites en mots. */
export function nomDuChat(nonLus: number, attention = false): string {
  const lus = nonLus <= 0 ? "" : nonLus === 1 ? ", 1 conversation non lue" : `, ${nonLus} conversations non lues`;
  return `Chat${lus}${attention ? `, ${ATTENTION}` : ""}`;
}

/**
 * Nom d'un onglet, à l'écran (infobulle) comme au lecteur d'écran : le titre entier, même
 * tronqué dans la barre, puis son état, sa pastille et son épingle, en mots.
 */
export function nomDeLOnglet(onglet: EtatOnglet): string {
  const parts = [onglet.titre];
  if (onglet.detail) parts.push(onglet.detail);
  // Une alerte que le détail ne dit pas déjà.
  if (onglet.alerte && !onglet.detail?.includes(onglet.alerte)) parts.push(onglet.alerte);
  if (onglet.pastille > 0) parts.push(onglet.pastille === 1 ? "1 nouveauté" : `${onglet.pastille} nouveautés`);
  if (onglet.epingle) parts.push("épinglé");
  return parts.join(", ");
}

/**
 * Le détail à montrer à côté d'une alerte : l'alerte a sa place à elle dans l'onglet, avec
 * son signe, et ne s'écrit pas deux fois.
 */
export function detailSansAlerte(onglet: EtatOnglet): string | null {
  const { detail, alerte } = onglet;
  if (!detail || !alerte) return detail;
  const reste = detail
    .split(", ")
    .filter((part) => part !== alerte)
    .join(", ");
  return reste || null;
}

/** « Fermer l'onglet Studio et arrêter » : le nom du bouton dit ce que fermer entraîne. */
export function nomFermer(onglet: EtatOnglet): string {
  return `Fermer l’onglet ${onglet.titre}${onglet.fermeture ? ` ${onglet.fermeture}` : ""}`;
}

/** « Épingler l'onglet Studio » : l'état pressé du bouton dit s'il l'est. */
export const nomEpingler = (onglet: EtatOnglet) => `Épingler l’onglet ${onglet.titre}`;

/** Ce qui s'annonce après une fermeture : « Onglet Studio fermé, enregistrement arrêté. » */
export function annonceFermeture(onglet: EtatOnglet): string {
  return `Onglet ${onglet.titre} fermé${onglet.apresFermeture ? `, ${onglet.apresFermeture}` : ""}.`;
}

export const annonceEpingle = (onglet: EtatOnglet, epingle: boolean) =>
  `Onglet ${onglet.titre} ${epingle ? "épinglé : il reviendra au prochain lancement" : "désépinglé"}.`;

/** Titre de la fenêtre quand un autre onglet que le chat est devant. */
export const titreDeFenetre = (titre: string) => `${titre} – Alpaga`;

// ----------------------------------------------------------------- clavier

/**
 * Onglet où va le focus pour une touche, dans une barre de `count` onglets : ← et →
 * tournent, Début et Fin vont aux bouts. `null` : la touche n'est pas pour la barre.
 */
export function voisin(index: number, key: string, count: number): number | null {
  if (count <= 0) return null;
  switch (key) {
    case "ArrowRight":
      return (index + 1) % count;
    case "ArrowLeft":
      return (index - 1 + count) % count;
    case "Home":
      return 0;
    case "End":
      return count - 1;
    default:
      return null;
  }
}

/** Une touche, telle que le navigateur la donne. */
export type Touche = Pick<KeyboardEvent, "key" | "code" | "ctrlKey" | "shiftKey" | "altKey" | "metaKey">;

/**
 * Le geste d'onglets que vaut une touche sous Windows, où il n'y a pas de barre de menus :
 * Ctrl+Tab et Ctrl+Maj+Tab tournent, Ctrl+1 à Ctrl+9 vont à un onglet, Ctrl+W ferme celui
 * qui est devant. La même règle que `coque/touches.rs`, qui lit les touches quand le focus
 * est dans la page d'un onglet. `null` : la touche n'est pas pour les onglets.
 */
export function geste(t: Touche, etat: EtatCoque): { activer: string } | { fermer: string } | "rien" | null {
  if (!barreVisible(etat) || !t.ctrlKey || t.altKey || t.metaKey) return null;
  const actif = ongletActif(etat);
  if (t.key === "Tab") {
    const index = etat.onglets.findIndex((o) => o.id === actif.id);
    const suivant = voisin(index, t.shiftKey ? "ArrowLeft" : "ArrowRight", etat.onglets.length);
    return suivant === null ? "rien" : { activer: etat.onglets[suivant].id };
  }
  if (t.shiftKey) return null;
  if (t.key.toLowerCase() === "w") return actif.fermable ? { fermer: actif.id } : "rien";
  // La touche, pas le caractère : sur un clavier français, les chiffres demandent Maj.
  const rang = /^Digit([1-9])$/.exec(t.code)?.[1];
  if (!rang) return null;
  const vise = ongletDuRang(etat, Number(rang));
  return vise ? { activer: vise.id } : "rien";
}

// -------------------------------------------------------------- évolutions
//
// Les mêmes règles que le moteur. La simulation du navigateur s'en sert, pour que la barre
// essayée soit la vraie.

/** Sans autre onglet que le chat, il n'y a plus de barre : l'état redevient vide. */
function range(onglets: EtatOnglet[], actif: string): EtatCoque {
  if (!onglets.some((o) => o.id !== CHAT)) return SANS_ONGLET;
  return { onglets, actif: onglets.some((o) => o.id === actif) ? actif : CHAT };
}

export function apresActivation(etat: EtatCoque, id: string): EtatCoque {
  return etat.onglets.some((o) => o.id === id) ? { ...etat, actif: id } : etat;
}

/**
 * Fermer un onglet le retire, épinglé ou non. S'il était devant, son voisin de gauche le
 * remplace, donc le chat en dernier recours. Le chat ne se ferme pas.
 */
export function apresFermeture(etat: EtatCoque, id: string): EtatCoque {
  const index = etat.onglets.findIndex((o) => o.id === id);
  if (index < 0 || !etat.onglets[index].fermable) return etat;
  const reste = etat.onglets.filter((o) => o.id !== id);
  const actif = etat.actif === id ? (etat.onglets[index - 1]?.id ?? CHAT) : etat.actif;
  return range(reste, actif);
}

export function apresEpingle(etat: EtatCoque, id: string, epingle: boolean): EtatCoque {
  return { ...etat, onglets: etat.onglets.map((o) => (o.id === id && o.epinglable ? { ...o, epingle } : o)) };
}

/**
 * La page de l'onglet a fini d'elle-même (on a arrêté depuis sa page). Épinglé, il
 * reste, vide, sans changer de place ; sinon il se ferme.
 */
export function apresFin(etat: EtatCoque, id: string, vide: EtatOnglet["vide"]): EtatCoque {
  const onglet = etat.onglets.find((o) => o.id === id);
  if (!onglet) return etat;
  if (!onglet.epingle) return apresFermeture(etat, id);
  const fini: EtatOnglet = { ...onglet, etat: "vide", detail: null, fermeture: null, apresFermeture: null, alerte: null, vide };
  return { ...etat, onglets: etat.onglets.map((o) => (o.id === id ? fini : o)) };
}

/**
 * Un onglet de plus, ou la page d'un onglet vide qui s'ouvre. Un seul exemplaire par
 * identifiant : `null` si celui-ci a déjà sa page.
 */
export function apresOuverture(etat: EtatCoque, onglet: EtatOnglet): EtatCoque | null {
  const present = etat.onglets.find((o) => o.id === onglet.id);
  if (present && present.etat !== "vide") return null;
  const base = etat.onglets.length ? etat.onglets : [ONGLET_CHAT];
  const onglets = present
    ? base.map((o) => (o.id === onglet.id ? { ...onglet, epingle: present.epingle } : o))
    : [...base, onglet];
  return { onglets, actif: onglet.id };
}
