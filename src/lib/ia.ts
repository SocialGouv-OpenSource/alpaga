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
import { errorText } from "./format";
import { isTauri } from "./links";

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
  /** Conversations fictives que le moteur sait résumer. */
  conversations: string[];
}

/** Ce qui va partir, tel que le moteur l’a préparé. */
export interface IaApercu {
  messages: number;
  auteurs: number;
  /** Premier et dernier message, « 2026-12-15T10:02 ». */
  debut: string;
  fin: string;
  piecesEcartees: number;
  /** Le texte exact envoyé, après la consigne. */
  texte: string;
  consigne: string;
  fournisseur: string;
  hote: string;
  hebergement: string;
  modele: string;
  /** Faux : il manque la clé de ce fournisseur. */
  pret: boolean;
}

export interface IaResume {
  demande: number;
  apercu: IaApercu;
  /** `flux` : le texte arrive ; `fini`, `erreur`, `arrete` : terminé. */
  etat: "flux" | "fini" | "erreur" | "arrete";
  texte: string;
  erreur: string | null;
}

type IaEvenement =
  | { kind: "texte"; demande: number; texte: string }
  | { kind: "fin"; demande: number }
  | { kind: "erreur"; demande: number; message: string };

/** Ce que la page demande au moteur. */
interface Moteur {
  etat(): Promise<IaEtat>;
  regler(active: boolean, fournisseur: string, modele: string): Promise<IaEtat>;
  saisirCle(fournisseur: string): Promise<boolean>;
  effacerCle(fournisseur: string): Promise<void>;
  apercu(conversation: string): Promise<IaApercu>;
  resumer(conversation: string, demande: number): Promise<void>;
  annuler(demande: number): Promise<void>;
  ecouter(recevoir: (e: IaEvenement) => void): void;
}

const moteurTauri: Moteur = {
  etat: () => invoke<IaEtat>("ia_etat"),
  regler: (active, fournisseur, modele) => invoke<IaEtat>("ia_regler", { active, fournisseur, modele }),
  saisirCle: (fournisseur) => invoke<boolean>("ia_saisir_cle", { fournisseur }),
  effacerCle: (fournisseur) => invoke<void>("ia_effacer_cle", { fournisseur }),
  apercu: (conversation) => invoke<IaApercu>("ia_apercu", { conversation }),
  resumer: (conversation, demande) => invoke<void>("ia_resumer", { conversation, demande }),
  annuler: (demande) => invoke<void>("ia_annuler", { demande }),
  ecouter: (recevoir) => void listen<IaEvenement>("ia-resume", (e) => recevoir(e.payload)),
};

/**
 * `?ia-simulee` dans l'adresse (essais, maquettes, hors de l'app) : un moteur simulé dans
 * la page, pour voir les écrans dans un navigateur. Rien ne part nulle part ; le « résumé »
 * est la liste des points attendus de la conversation fictive.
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
        hebergement: "Ce Mac : rien ne sort de l’appareil, aucun modèle n’est appelé",
        modeles: ["simulation"],
        cle: false,
        cleEnregistree: false,
      },
    ],
    conversations: corpus.conversations.map((c) => c.id),
  };
  let recevoir: (e: IaEvenement) => void = () => {};
  const minuteries = new Map<number, number>();
  const copie = () => structuredClone(etat);
  const trouver = (id: string) => {
    const conversation = corpus.conversations.find((c) => c.id === id);
    if (!conversation) throw new Error("Cette conversation n’est pas une conversation fictive de l’essai.");
    return conversation;
  };
  const personnes: Record<string, string> = corpus.personnes;
  return {
    depart: copie(),
    etat: async () => copie(),
    regler: async (active, fournisseur, modele) => {
      Object.assign(etat, { active, fournisseur, modele });
      return copie();
    },
    saisirCle: async (fournisseur) => {
      const f = etat.fournisseurs.find((x) => x.id === fournisseur);
      if (f) f.cleEnregistree = true;
      return true;
    },
    effacerCle: async (fournisseur) => {
      const f = etat.fournisseurs.find((x) => x.id === fournisseur);
      if (f) f.cleEnregistree = false;
    },
    apercu: async (id) => {
      const conversation = trouver(id);
      const f = etat.fournisseurs.find((x) => x.id === etat.fournisseur) ?? etat.fournisseurs[0];
      const nonLus = conversation.messages.slice(conversation.nonLusDepuis);
      const lignes = nonLus.map((m) => `[${m.le.replace("T", " ")}] ${(personnes[m.de] ?? "Quelqu’un").split(" ")[0]} : ${m.texte}`);
      return {
        messages: nonLus.length,
        auteurs: new Set(nonLus.map((m) => m.de)).size,
        debut: nonLus[0].le,
        fin: nonLus[nonLus.length - 1].le,
        piecesEcartees: nonLus.filter((m) => "piece" in m).length,
        texte: `Messages non lus (${nonLus.length}). Le lecteur est désigné par « @vous ».\n\n${lignes.join("\n")}`,
        consigne: "(Simulation dans le navigateur : dans l’app, la consigne et le texte exacts sont composés par le moteur.)",
        fournisseur: f.nom,
        hote: f.hote,
        hebergement: f.hebergement,
        modele: etat.modele,
        pret: !f.cle || f.cleEnregistree,
      };
    },
    resumer: async (id, demande) => {
      const { attendus, sujet } = trouver(id);
      const liste = (points: string[]) => (points.length ? points.map((p) => `- ${p}`).join("\n") : "Aucune");
      const mots =
        `[Simulation : aucun modèle n’a été appelé.]\n\nEn bref : ${sujet}.\n\nDécisions :\n${liste(attendus.decisions)}\n\nQuestions pour vous :\n${liste(attendus.questions)}\n\nÉchéances :\n${liste(attendus.echeances)}`.match(
          /\s*\S+/g,
        ) ?? [];
      let rang = 0;
      const minuterie = window.setInterval(() => {
        if (rang < mots.length) recevoir({ kind: "texte", demande, texte: mots[rang++] });
        else {
          window.clearInterval(minuterie);
          recevoir({ kind: "fin", demande });
        }
      }, 25);
      minuteries.set(demande, minuterie);
    },
    annuler: async (demande) => window.clearInterval(minuteries.get(demande)),
    ecouter: (f) => {
      recevoir = f;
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
}

// Simulation dans le navigateur : l'état est connu dès la création de la démo.
let memoire: Memoire = { etat: simule?.depart ?? null, resumes: {} };
const abonnes = new Set<() => void>();
let prochaine = 1;
let ecoute = false;
if (simule) {
  ecoute = true;
  simule.ecouter((e) => recevoir(e));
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

/** La conversation est-elle une conversation fictive que le moteur sait résumer ? */
export const iaResumable = (etat: IaEtat | null, roomId: string) =>
  !!etat?.essai && etat.active && etat.conversations.includes(roomId);

function recevoir(e: IaEvenement) {
  const [conversation, resume] = Object.entries(memoire.resumes).find(([, r]) => r.demande === e.demande) ?? [];
  // Un résumé arrêté ou remplacé : ce qui arrive encore est ignoré.
  if (!conversation || !resume || resume.etat !== "flux") return;
  const suite: IaResume =
    e.kind === "texte"
      ? { ...resume, texte: resume.texte + e.texte }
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
  }
  try {
    poser({ etat: await moteur.etat() });
  } catch {
    // Moteur sans ces commandes : la fonction n'existe pas.
    poser({ etat: null });
  }
  return memoire.etat;
}

/** Rend le message d'erreur, ou `null`. */
async function tenter(action: () => Promise<IaEtat | void>): Promise<string | null> {
  if (!moteur) return "Le résumé par IA n’existe pas dans cette version.";
  try {
    const etat = (await action()) ?? (await moteur.etat());
    poser({ etat });
    return null;
  } catch (e) {
    return errorText(e);
  }
}

export const reglerIa = (active: boolean, fournisseur: string, modele: string) =>
  tenter(() => moteur!.regler(active, fournisseur, modele));

/** La clé se saisit dans une fenêtre du système, hors de la page. */
export const saisirCleIa = (fournisseur: string) => tenter(async () => void (await moteur!.saisirCle(fournisseur)));

export const effacerCleIa = (fournisseur: string) => tenter(() => moteur!.effacerCle(fournisseur));

/** Ce qui va partir pour cette conversation. Rien n'est envoyé. */
export async function apercuIa(conversation: string): Promise<IaApercu> {
  if (!moteur) throw new Error("Le résumé par IA n’existe pas dans cette version.");
  return moteur.apercu(conversation);
}

/** Après confirmation de l'agent : le moteur envoie, et le résumé arrive au fil de l'eau. */
export async function lancerResume(conversation: string, apercu: IaApercu) {
  if (!moteur) return;
  const demande = prochaine++;
  const depart: IaResume = { demande, apercu, etat: "flux", texte: "", erreur: null };
  poser({ resumes: { ...memoire.resumes, [conversation]: depart } });
  try {
    await moteur.resumer(conversation, demande);
  } catch (e) {
    const resume = memoire.resumes[conversation];
    if (resume?.demande === demande) {
      poser({ resumes: { ...memoire.resumes, [conversation]: { ...resume, etat: "erreur", erreur: errorText(e) } } });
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

// ---------------------------------------------------------------- la démo

export interface IaCanalDemo {
  id: string;
  canal: string;
  sujet: string;
  /** Rang du premier message non lu. */
  nonLusDepuis: number;
  messages: { de: string; le: string; texte: string; piece?: string }[];
}

/** Équipe de la démo qui range les conversations fictives de l'essai. */
export const IA_EQUIPE = "!ia:demo";

/** Les conversations fictives et leurs personnes, pour la démo ; rien sans moteur d'essai. */
export function iaDemo(): { personnes: Record<string, string>; canaux: IaCanalDemo[] } | null {
  if (!iaEssai()) return null;
  const connues = new Set(memoire.etat?.conversations);
  return { personnes: corpus.personnes, canaux: corpus.conversations.filter((c) => connues.has(c.id)) };
}
