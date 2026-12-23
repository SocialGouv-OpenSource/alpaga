// Les appels, à l'essai : ce que le bouton d'appel demande au moteur
// (`src-tauri/src/appel.rs`). Dans le navigateur, la simulation de la barre d'onglets
// (`?onglets=refus`) le remplace : un appel est en cours dans chaque canal, et un autre
// appel est déjà ouvert dans son onglet.

import { invoke } from "@tauri-apps/api/core";
import { SCENARIO, moteur as coque } from "../coque/moteur";

export interface EtatAppel {
  enCours: boolean;
  participants: number;
}

/** Ce que le moteur répond à « Rejoindre » (`Joining`, dans `src-tauri/src/appel.rs`). */
export type Suite =
  | { suite: "ouvert" }
  /** Rien n'est ouvert : des participants passent par un autre service d'appel. */
  | { suite: "autreService"; participants: number }
  /** Rien n'est ouvert : un appel l'est déjà, dans un autre salon. Un seul à la fois. */
  | { suite: "dejaOuvert" };

export interface MoteurVisio {
  etat(roomId: string): Promise<EtatAppel>;
  rejoindre(roomId: string, dark: boolean, malgreTout: boolean): Promise<Suite>;
  /** Met devant l'onglet de l'appel ouvert. */
  versLAppel(): void;
}

/** Clé de la visio dans la coque : l'identifiant de son onglet. */
const ONGLET = "visio";

const reel: MoteurVisio = {
  etat: (roomId) => invoke<EtatAppel>("appel_etat", { roomId }),
  rejoindre: (roomId, dark, malgreTout) => invoke<Suite>("appel_rejoindre", { roomId, dark, malgreTout }),
  versLAppel: () => coque.activer(ONGLET),
};

const simule: MoteurVisio = {
  etat: () => Promise.resolve({ enCours: SCENARIO === "refus", participants: 2 }),
  rejoindre: () => Promise.resolve({ suite: "dejaOuvert" }),
  versLAppel: () => coque.activer(ONGLET),
};

export const visio: MoteurVisio = SCENARIO ? simule : reel;
