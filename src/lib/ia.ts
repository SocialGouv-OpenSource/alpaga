// Prototype « Résumer les non-lus de ce canal » (hors tronc, à ne pas livrer) : ce que
// la page en sait. Elle n'a aucun accès au réseau (CSP) et ne connaît jamais la clé
// d'API : elle donne au moteur l'identifiant d'une conversation fictive, reçoit l'aperçu
// de ce qui va partir, puis le résumé par l'événement « ia-resume ». Le résumé reste
// ici, en mémoire : ni stockage de la page, ni base, ni journal.
//
// La garde est dans le moteur (src-tauri/src/ia.rs) : rien de ce fichier n'autorise un
// envoi. Sans moteur d'essai (app publiée, navigateur), la fonction n'apparaît pas.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useSyncExternalStore } from "react";
import corpus from "./ia-conversations.json";
import { isTauri } from "./links";
import type { Channel } from "./types";

export interface IaFournisseur {
  id: string;
  nom: string;
  /** Nom d’hôte appelé par le moteur. */
  hote: string;
  hebergement: string;
  /** Modèles proposés ; le premier est celui par défaut. */
  modeles: string[];
  /** Ce fournisseur demande-t-il une clé d’API ? */
  cle: boolean;
  /** La clé est dans le trousseau. La page n’en sait pas plus. */
  cleEnregistree: boolean;
}

export interface IaEtat {
  /** Le moteur sait résumer : version d’essai seulement. */
  essai: boolean;
  /** Le réglage de l’agent ; désactivé par défaut. */
  active: boolean;
  fournisseur: string;
  modele: string;
  fournisseurs: IaFournisseur[];
  /** Conversations fictives que le moteur connaît. */
  conversations: string[];
  /** Salons chiffrés où l’agent a autorisé le résumé, un par un. */
  salonsAutorises: string[];
}

/** Ce que le nettoyage a remplacé dans le texte, en nombres. */
export interface IaRetraits {
  identifiants: number;
  adresses: number;
  telephones: number;
  noms: number;
}

/** Ce qui va partir, tel que le moteur l’a préparé. */
export interface IaApercu {
  messages: number;
  auteurs: number;
  /** Premier et dernier message, « 2026-12-15T10:02 ». */
  debut: string;
  fin: string;
  piecesEcartees: number;
  /** Réponses dans un fil, parmi les messages envoyés. */
  fils: number;
  /** Messages supprimés par leur auteur, ou illisibles sur cet appareil : ils ne partent pas. */
  supprimes: number;
  illisibles: number;
  /** Messages plus anciens laissés de côté : trop nombreux. */
  ecartes: number;
  /** Messages dont seul le début part : trop longs. */
  raccourcis: number;
  /** La dernière position lue n’a pas été retrouvée : la liste peut être incomplète. */
  incomplet: boolean;
  retraits: IaRetraits;
  /** Le texte exact de chaque demande, après la consigne. */
  lots: string[];
  consigne: string;
  /** Plusieurs lots : la consigne de la demande qui réunit leurs relevés. */
  synthese: string | null;
  fournisseur: string;
  hote: string;
  hebergement: string;
  modele: string;
  /** Salon chiffré : l’agent a autorisé le résumé ici. */
  chiffre: boolean;
  /** Faux : il manque la clé de ce fournisseur. */
  pret: boolean;
}

/** Un refus du moteur ; `code` dit quelle suite proposer. */
export interface IaRefus {
  code: string;
  message: string;
}

export interface IaResume {
  demande: number;
  apercu: IaApercu;
  /** `flux` : le texte arrive ; `fini`, `erreur`, `arrete` : terminé. */
  etat: "flux" | "fini" | "erreur" | "arrete";
  texte: string;
  /** Plusieurs lots : combien sont déjà relevés. */
  partie: { faite: number; total: number } | null;
  erreur: string | null;
}

/** Une ligne du journal des envois : des nombres, jamais de contenu. */
export interface IaLigne {
  /** L’heure de la demande, en millisecondes. */
  id: number;
  salon: string;
  fournisseur: string;
  hote: string;
  modele: string;
  messages: number;
  caracteres: number;
  demandes: number;
  /** `parti` (pas de réponse connue), `ok` ou `erreur`. */
  issue: string;
  dureeMs: number | null;
  erreur: string | null;
}

/** Les trois fichiers d'une évaluation, dans Téléchargements. */
export interface IaRapport {
  /** La grille à lire : points attendus et réponses, à l'aveugle. */
  grille: string;
  /** Les notes à remplir, une ligne par réponse. */
  notes: string;
  /** Quelle lettre est quel modèle : pas pour les personnes qui notent. */
  cle: string;
  demandes: number;
  erreurs: number;
}

/** L'évaluation du français : les vingt conversations fictives, par un ou deux modèles. */
export interface IaEvaluation {
  etat: "cours" | "fini" | "erreur" | "arrete";
  faite: number;
  total: number;
  rapport: IaRapport | null;
  erreur: string | null;
}

type IaAvancee =
  | { kind: "avance"; faite: number; total: number }
  | { kind: "fin"; rapport: IaRapport }
  | { kind: "erreur"; message: string };

type IaEvenement =
  | { kind: "texte"; demande: number; texte: string }
  | { kind: "partie"; demande: number; faite: number; total: number }
  | { kind: "fin"; demande: number }
  | { kind: "erreur"; demande: number; message: string };

/** Ce que la page demande au moteur. */
interface Moteur {
  etat(): Promise<IaEtat>;
  regler(active: boolean, fournisseur: string, modele: string): Promise<IaEtat>;
  autoriserSalon(salon: string, autorise: boolean): Promise<IaEtat>;
  saisirCle(fournisseur: string): Promise<boolean>;
  effacerCle(fournisseur: string): Promise<void>;
  apercu(conversation: string, decalage: number): Promise<IaApercu>;
  resumer(conversation: string, demande: number, decalage: number): Promise<void>;
  annuler(demande: number): Promise<void>;
  journal(): Promise<IaLigne[]>;
  effacerJournal(): Promise<void>;
  ecouter(recevoir: (e: IaEvenement) => void): void;
  /** Combien de demandes l'évaluation ferait partir ; refuse comme elle. */
  evaluationPrevue(secondModele: string | null): Promise<number>;
  evaluer(secondModele: string | null, decalage: number): Promise<number>;
  arreterEvaluation(): Promise<void>;
  montrerGrille(): Promise<void>;
  ecouterEvaluation(recevoir: (e: IaAvancee) => void): void;
}

const moteurTauri: Moteur = {
  etat: () => invoke<IaEtat>("ia_etat"),
  regler: (active, fournisseur, modele) => invoke<IaEtat>("ia_regler", { active, fournisseur, modele }),
  autoriserSalon: (salon, autorise) => invoke<IaEtat>("ia_autoriser_salon", { salon, autorise }),
  saisirCle: (fournisseur) => invoke<boolean>("ia_saisir_cle", { fournisseur }),
  effacerCle: (fournisseur) => invoke<void>("ia_effacer_cle", { fournisseur }),
  apercu: (conversation, decalage) => invoke<IaApercu>("ia_apercu", { conversation, decalage }),
  resumer: (conversation, demande, decalage) => invoke<void>("ia_resumer", { conversation, demande, decalage }),
  annuler: (demande) => invoke<void>("ia_annuler", { demande }),
  journal: () => invoke<IaLigne[]>("ia_journal"),
  effacerJournal: () => invoke<void>("ia_effacer_journal"),
  ecouter: (recevoir) => void listen<IaEvenement>("ia-resume", (e) => recevoir(e.payload)),
  evaluationPrevue: (secondModele) => invoke<number>("ia_evaluation_prevue", { secondModele }),
  evaluer: (secondModele, decalage) => invoke<number>("ia_evaluer", { secondModele, decalage }),
  arreterEvaluation: () => invoke<void>("ia_arreter_evaluation"),
  montrerGrille: () => invoke<void>("ia_montrer_grille"),
  ecouterEvaluation: (recevoir) => void listen<IaAvancee>("ia-evaluation", (e) => recevoir(e.payload)),
};

/** Ce que le moteur refuse ou rate : un objet `{ code, message }`, ou un texte. */
export function refusDe(erreur: unknown): IaRefus {
  if (typeof erreur === "object" && erreur !== null && "message" in erreur && typeof erreur.message === "string") {
    const code = "code" in erreur && typeof erreur.code === "string" ? erreur.code : "erreur";
    return { code, message: erreur.message };
  }
  return { code: "erreur", message: typeof erreur === "string" ? erreur : "Erreur inattendue." };
}

/** Les conversations fictives, jeu d’évaluation puis salons exclus. */
const FICTIVES = [...corpus.conversations, ...corpus.horsEvaluation];

/**
 * `?ia-simulee` dans l'adresse (essais, maquettes, hors de l'app) : un moteur simulé dans
 * la page, pour voir les écrans dans un navigateur. Rien ne part nulle part ; le « résumé »
 * est la liste des points attendus de la conversation fictive. Il rejoue les refus du
 * vrai moteur (exclusions, salon chiffré non autorisé), pas son nettoyage du texte.
 */
const SIMULEE =
  !isTauri() && typeof location !== "undefined" && new URLSearchParams(location.search).has("ia-simulee");

function moteurSimule(): Moteur & { depart: IaEtat } {
  const etat: IaEtat = {
    essai: true,
    active: false,
    fournisseur: "scaleway",
    modele: "deepseek-v4.1-flash-1017",
    fournisseurs: [
      {
        id: "scaleway",
        nom: "Scaleway",
        hote: "api.scaleway.ai",
        hebergement: "Hébergeur français, centres de données à Paris",
        modeles: ["deepseek-v4.1-flash-1017", "deepseek-v4-flash-0731"],
        cle: true,
        cleEnregistree: false,
      },
      {
        id: "local",
        nom: "Faux serveur local",
        hote: "127.0.0.1:8787",
        hebergement: "Ce Mac\u00a0: rien ne sort de l’appareil, aucun modèle n’est appelé",
        modeles: ["simulation"],
        cle: false,
        cleEnregistree: false,
      },
    ],
    conversations: FICTIVES.map((c) => c.id),
    salonsAutorises: [],
  };
  let recevoir: (e: IaEvenement) => void = () => {};
  let recevoirAvancee: (e: IaAvancee) => void = () => {};
  let evaluationSimulee = 0;
  const minuteries = new Map<number, number>();
  const journal: IaLigne[] = [];
  const copie = () => structuredClone(etat);
  const refuser = (code: string, message: string): never => {
    throw { code, message } satisfies IaRefus;
  };
  const fournisseur = () => etat.fournisseurs.find((x) => x.id === etat.fournisseur) ?? etat.fournisseurs[0];
  /** La garde du vrai moteur, rejouée : les mêmes refus, dans le même ordre. */
  const trouver = (id: string) => {
    if (!etat.active) refuser("desactive", "Le résumé par IA est désactivé dans les réglages.");
    const conversation: IaCanalDemo | undefined = FICTIVES.find((c) => c.id === id);
    if (!conversation) {
      return refuser("conversationInconnue", "Cette conversation n’est pas une conversation fictive de l’essai.");
    }
    if (conversation.direct) {
      refuser("messageDirect", "Les messages directs ne sont jamais résumés\u00a0: rien n’en part vers un modèle.");
    }
    if (conversation.externes) {
      refuser(
        "ouvertAuxExternes",
        "Ce salon est ouvert à des externes\u00a0: il n’est jamais résumé, et rien n’en part vers un modèle.",
      );
    }
    if (conversation.chiffre !== false && !etat.salonsAutorises.includes(id)) {
      refuser(
        "salonNonAutorise",
        "Ce salon est chiffré\u00a0: le résumer envoie ses messages déchiffrés à un modèle. Autorisez-le d’abord, pour ce salon seulement.",
      );
    }
    return conversation;
  };
  const personnes: Record<string, string> = corpus.personnes;
  const apercu = (id: string): IaApercu => {
    const conversation = trouver(id);
    const f = fournisseur();
    const nonLus = conversation.messages.slice(conversation.nonLusDepuis);
    const lignes = nonLus.map(
      (m) => `[${m.le.replace("T", " ")}] ${(personnes[m.de] ?? "Quelqu’un").split(" ")[0]}\u00a0: ${m.texte}`,
    );
    return {
      messages: nonLus.length,
      auteurs: new Set(nonLus.map((m) => m.de)).size,
      debut: nonLus[0].le,
      fin: nonLus[nonLus.length - 1].le,
      piecesEcartees: nonLus.filter((m) => m.piece).length,
      fils: 0,
      supprimes: 0,
      illisibles: 0,
      ecartes: 0,
      raccourcis: 0,
      incomplet: false,
      retraits: { identifiants: 0, adresses: 0, telephones: 0, noms: 0 },
      lots: [`Messages non lus (${nonLus.length}). Le lecteur est désigné par «\u00a0@vous\u00a0».\n\n${lignes.join("\n")}`],
      consigne: "(Simulation dans le navigateur\u00a0: dans l’app, la consigne et le texte exacts sont composés par le moteur.)",
      synthese: null,
      fournisseur: f.nom,
      hote: f.hote,
      hebergement: f.hebergement,
      modele: etat.modele,
      chiffre: conversation.chiffre !== false,
      pret: !f.cle || f.cleEnregistree,
    };
  };
  return {
    depart: copie(),
    etat: async () => copie(),
    regler: async (active, choisi, modele) => {
      Object.assign(etat, { active, fournisseur: choisi, modele });
      return copie();
    },
    autoriserSalon: async (salon, autorise) => {
      etat.salonsAutorises = etat.salonsAutorises.filter((autre) => autre !== salon);
      if (autorise) etat.salonsAutorises.push(salon);
      return copie();
    },
    saisirCle: async (choisi) => {
      const f = etat.fournisseurs.find((x) => x.id === choisi);
      if (f) f.cleEnregistree = true;
      return true;
    },
    effacerCle: async (choisi) => {
      const f = etat.fournisseurs.find((x) => x.id === choisi);
      if (f) f.cleEnregistree = false;
    },
    apercu: async (id) => apercu(id),
    resumer: async (id, demande) => {
      const vu = apercu(id);
      const { attendus, sujet } = trouver(id);
      const f = fournisseur();
      const ligne: IaLigne = {
        id: Date.now(),
        salon: id,
        fournisseur: f.nom,
        hote: f.hote,
        modele: etat.modele,
        messages: vu.messages,
        caracteres: vu.lots[0].length,
        demandes: 1,
        issue: "parti",
        dureeMs: null,
        erreur: null,
      };
      journal.unshift(ligne);
      const liste = (points: string[] = []) => (points.length ? points.map((p) => `- ${p}`).join("\n") : "Aucune");
      const mots =
        `[Simulation\u00a0: aucun modèle n’a été appelé.]\n\nEn bref\u00a0: ${sujet || "conversation fictive"}.\n\nDécisions\u00a0:\n${liste(attendus?.decisions)}\n\nQuestions pour vous\u00a0:\n${liste(attendus?.questions)}\n\nÉchéances\u00a0:\n${liste(attendus?.echeances)}`.match(
          /\s*\S+/g,
        ) ?? [];
      let rang = 0;
      const minuterie = window.setInterval(() => {
        if (rang < mots.length) recevoir({ kind: "texte", demande, texte: mots[rang++] });
        else {
          window.clearInterval(minuterie);
          Object.assign(ligne, { issue: "ok", dureeMs: Date.now() - ligne.id });
          recevoir({ kind: "fin", demande });
        }
      }, 25);
      minuteries.set(demande, minuterie);
    },
    annuler: async (demande) => window.clearInterval(minuteries.get(demande)),
    journal: async () => structuredClone(journal),
    effacerJournal: async () => void journal.splice(0),
    ecouter: (f) => {
      recevoir = f;
    },
    // L'évaluation simulée : la même garde, une avancée, et des noms de fichiers sans fichier.
    evaluationPrevue: async (second) => {
      if (!etat.active) refuser("desactive", "Le résumé par IA est désactivé dans les réglages.");
      const f = fournisseur();
      if (f.cle && !f.cleEnregistree) refuser("cleAbsente", "Aucune clé d’API n’est enregistrée pour ce fournisseur.");
      return corpus.conversations.length * (second ? 2 : 1);
    },
    evaluer: async (second) => {
      const total = corpus.conversations.length * (second ? 2 : 1);
      let faite = 0;
      evaluationSimulee = window.setInterval(() => {
        faite += 1;
        if (faite < total) recevoirAvancee({ kind: "avance", faite, total });
        else {
          window.clearInterval(evaluationSimulee);
          const nom = "(simulation, aucun fichier écrit) alpaga-evaluation-ia";
          recevoirAvancee({
            kind: "fin",
            rapport: { grille: `${nom}.html`, notes: `${nom}-notes.csv`, cle: `${nom}-cle.csv`, demandes: total, erreurs: 0 },
          });
        }
      }, 40);
      return total;
    },
    arreterEvaluation: async () => window.clearInterval(evaluationSimulee),
    montrerGrille: async () => {},
    ecouterEvaluation: (f) => {
      recevoirAvancee = f;
    },
  };
}

const simule = SIMULEE ? moteurSimule() : null;
const moteur: Moteur | null = isTauri() ? moteurTauri : simule;

// ---------------------------------------------------------------- état, en mémoire

interface Memoire {
  etat: IaEtat | null;
  /** Résumés de la session, par conversation. Jamais écrits nulle part. */
  resumes: Record<string, IaResume>;
  /** L'évaluation en cours ou finie, s'il y en a une. */
  evaluation: IaEvaluation | null;
}

// Simulation dans le navigateur : l'état est connu dès la création de la démo.
let memoire: Memoire = { etat: simule?.depart ?? null, resumes: {}, evaluation: null };
const abonnes = new Set<() => void>();
let prochaine = 1;
let ecoute = false;
if (simule) {
  ecoute = true;
  simule.ecouter((e) => recevoir(e));
  simule.ecouterEvaluation((e) => recevoirAvancee(e));
}

function poser(suite: Partial<Memoire>) {
  memoire = { ...memoire, ...suite };
  abonnes.forEach((prevenir) => prevenir());
}

function abonner(prevenir: () => void) {
  abonnes.add(prevenir);
  return () => void abonnes.delete(prevenir);
}

export function useIa<T>(choisir: (m: Memoire) => T): T {
  return useSyncExternalStore(abonner, () => choisir(memoire));
}

/** Le moteur sait-il résumer ? À lire après `chargerIa`. */
export const iaEssai = () => memoire.etat?.essai === true;

/** La conversation est-elle une conversation fictive que le moteur connaît, le réglage étant activé ? */
export const iaResumable = (etat: IaEtat | null, roomId: string) =>
  !!etat?.essai && etat.active && etat.conversations.includes(roomId);

/**
 * Pourquoi le résumé n'est jamais proposé dans ce canal, d'après ce que la page en sait.
 * Le moteur refuse de toute façon : ceci ne sert qu'à le dire sans attendre le clic.
 */
export function iaExclusion(c: Channel): string | null {
  if (c.kind === "dm" || c.kind === "group") return "Les messages directs ne sont jamais résumés.";
  if (c.external) return "Ce salon est ouvert à des externes\u00a0: il n’est jamais résumé.";
  return null;
}

/** L'écart de l'heure de l'appareil sur UTC, en minutes : le moteur n'a pas de fuseaux. */
const decalage = () => -new Date().getTimezoneOffset();

function recevoir(e: IaEvenement) {
  const [conversation, resume] = Object.entries(memoire.resumes).find(([, r]) => r.demande === e.demande) ?? [];
  // Un résumé arrêté ou remplacé : ce qui arrive encore est ignoré.
  if (!conversation || !resume || resume.etat !== "flux") return;
  const suite: IaResume =
    e.kind === "texte"
      ? { ...resume, texte: resume.texte + e.texte }
      : e.kind === "partie"
        ? { ...resume, partie: { faite: e.faite, total: e.total } }
        : e.kind === "fin"
          ? { ...resume, etat: "fini" }
          : { ...resume, etat: "erreur", erreur: e.message };
  poser({ resumes: { ...memoire.resumes, [conversation]: suite } });
}

/** Lit l'état du moteur, une fois ; sans moteur d'essai, la fonction reste absente. */
export async function chargerIa(): Promise<IaEtat | null> {
  if (!moteur) return null;
  if (!ecoute) {
    ecoute = true;
    moteur.ecouter(recevoir);
    moteur.ecouterEvaluation(recevoirAvancee);
  }
  try {
    poser({ etat: await moteur.etat() });
  } catch {
    // Moteur sans ces commandes : la fonction n'existe pas.
    poser({ etat: null });
  }
  return memoire.etat;
}

const ABSENT = "Le résumé par IA n’existe pas dans cette version.";

/** Rend le message d'erreur, ou `null`. */
async function tenter(action: () => Promise<IaEtat | void>): Promise<string | null> {
  if (!moteur) return ABSENT;
  try {
    const etat = (await action()) ?? (await moteur.etat());
    poser({ etat });
    return null;
  } catch (e) {
    return refusDe(e).message;
  }
}

export const reglerIa = (active: boolean, fournisseur: string, modele: string) =>
  tenter(() => moteur!.regler(active, fournisseur, modele));

/** Un geste de l'agent, salon par salon : autoriser le résumé d'un salon chiffré, ou le retirer. */
export const autoriserSalonIa = (salon: string, autorise: boolean) =>
  tenter(() => moteur!.autoriserSalon(salon, autorise));

/** La clé se saisit dans une fenêtre du système, hors de la page. */
export const saisirCleIa = (fournisseur: string) => tenter(async () => void (await moteur!.saisirCle(fournisseur)));

export const effacerCleIa = (fournisseur: string) => tenter(() => moteur!.effacerCle(fournisseur));

/** Ce qui va partir pour cette conversation, ou pourquoi le moteur refuse. Rien n'est envoyé. */
export async function apercuIa(conversation: string): Promise<{ apercu: IaApercu } | { refus: IaRefus }> {
  if (!moteur) return { refus: { code: "horsEssai", message: ABSENT } };
  try {
    return { apercu: await moteur.apercu(conversation, decalage()) };
  } catch (e) {
    return { refus: refusDe(e) };
  }
}

/** Après confirmation de l'agent : le moteur envoie, et le résumé arrive au fil de l'eau. */
export async function lancerResume(conversation: string, apercu: IaApercu) {
  if (!moteur) return;
  const demande = prochaine++;
  const depart: IaResume = { demande, apercu, etat: "flux", texte: "", partie: null, erreur: null };
  poser({ resumes: { ...memoire.resumes, [conversation]: depart } });
  try {
    await moteur.resumer(conversation, demande, decalage());
  } catch (e) {
    const resume = memoire.resumes[conversation];
    if (resume?.demande === demande) {
      const erreur = refusDe(e).message;
      poser({ resumes: { ...memoire.resumes, [conversation]: { ...resume, etat: "erreur", erreur } } });
    }
  }
}

export function arreterResume(conversation: string) {
  const resume = memoire.resumes[conversation];
  if (!resume || resume.etat !== "flux") return;
  void moteur?.annuler(resume.demande).catch(() => {});
  poser({ resumes: { ...memoire.resumes, [conversation]: { ...resume, etat: "arrete" } } });
}

/** Ferme le résumé : il n'en reste rien. */
export function oublierResume(conversation: string) {
  arreterResume(conversation);
  const { [conversation]: _, ...resumes } = memoire.resumes;
  poser({ resumes });
}

/** Déconnexion, sortie de la démo : tous les résumés sont oubliés. */
export function oublierResumes() {
  Object.keys(memoire.resumes).forEach(arreterResume);
  poser({ resumes: {} });
}

/** Le journal des envois, du plus récent au plus ancien : des nombres, jamais de contenu. */
export async function journalIa(): Promise<IaLigne[]> {
  return moteur ? moteur.journal().catch(() => []) : [];
}

export async function effacerJournalIa(): Promise<string | null> {
  if (!moteur) return ABSENT;
  return moteur.effacerJournal().then(
    () => null,
    (e) => refusDe(e).message,
  );
}

// ---------------------------------------------------------------- l'évaluation

function recevoirAvancee(e: IaAvancee) {
  const evaluation = memoire.evaluation;
  // Arrêtée par l'agent : ce qui arrive encore est ignoré.
  if (!evaluation || evaluation.etat !== "cours") return;
  const suite: IaEvaluation =
    e.kind === "avance"
      ? { ...evaluation, faite: e.faite, total: e.total }
      : e.kind === "fin"
        ? { ...evaluation, etat: "fini", faite: e.rapport.demandes, rapport: e.rapport }
        : { ...evaluation, etat: "erreur", erreur: e.message };
  poser({ evaluation: suite });
}

/** Combien de demandes partiraient, ou pourquoi le moteur refuse. Rien n'est envoyé. */
export async function prevoirEvaluationIa(secondModele: string): Promise<{ demandes: number } | { refus: IaRefus }> {
  if (!moteur) return { refus: { code: "horsEssai", message: ABSENT } };
  try {
    return { demandes: await moteur.evaluationPrevue(secondModele.trim() || null) };
  } catch (e) {
    return { refus: refusDe(e) };
  }
}

/** Après confirmation de l'agent : les vingt conversations fictives partent, une par une. */
export async function lancerEvaluationIa(secondModele: string) {
  if (!moteur) return;
  poser({ evaluation: { etat: "cours", faite: 0, total: 0, rapport: null, erreur: null } });
  try {
    const total = await moteur.evaluer(secondModele.trim() || null, decalage());
    if (memoire.evaluation?.etat === "cours") poser({ evaluation: { ...memoire.evaluation, total } });
  } catch (e) {
    poser({ evaluation: { etat: "erreur", faite: 0, total: 0, rapport: null, erreur: refusDe(e).message } });
  }
}

export function arreterEvaluationIa() {
  const evaluation = memoire.evaluation;
  if (evaluation?.etat !== "cours") return;
  void moteur?.arreterEvaluation().catch(() => {});
  poser({ evaluation: { ...evaluation, etat: "arrete" } });
}

/** Montre la grille dans son dossier ; rend le message d'erreur, ou `null`. */
export async function montrerGrilleIa(): Promise<string | null> {
  if (!moteur) return ABSENT;
  return moteur.montrerGrille().then(
    () => null,
    (e) => refusDe(e).message,
  );
}

// ---------------------------------------------------------------- la démo

export interface IaCanalDemo {
  id: string;
  canal: string;
  sujet: string;
  /** Rang du premier message non lu. */
  nonLusDepuis: number;
  messages: { de: string; le: string; texte: string; piece?: string; modifie?: boolean; reactions?: (string | number)[][] }[];
  /** Salon chiffré (par défaut), message direct, salon ouvert à des externes. */
  chiffre?: boolean;
  direct?: boolean;
  externes?: boolean;
  /** Message direct : la clé de l'autre personne. */
  avec?: string;
  attendus?: { decisions: string[]; questions: string[]; echeances: string[] };
}

/** Équipe de la démo qui range les conversations fictives de l'essai. */
export const IA_EQUIPE = "!ia:demo";

/** Les conversations fictives et leurs personnes, pour la démo ; rien sans moteur d'essai. */
export function iaDemo(): { personnes: Record<string, string>; canaux: IaCanalDemo[] } | null {
  if (!iaEssai()) return null;
  const connues = new Set(memoire.etat?.conversations);
  return { personnes: corpus.personnes, canaux: FICTIVES.filter((c) => connues.has(c.id)) };
}
