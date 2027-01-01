// L'appel de groupe ouvert dans un onglet d'Alpaga (#1161) : ce que le chat en sait, et le geste
// « Rejoindre ». Le moteur (`src-tauri/src/appel.rs`) décide et refuse ; ici on ne fait que
// demander, et dire ce qu'il a répondu.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useEffect, useSyncExternalStore } from "react";
import { errorText } from "./format";
import { announce, channelById, channelTitle, closeModal, getState, openModal } from "./store";

/** L'appel ouvert : son salon, et si l'on y est entré. */
export interface AppelOuvert {
  roomId: string;
  joined: boolean;
}

/** Ce que « Rejoindre » a donné (`Joining`, côté moteur). */
export type Suite =
  | { suite: "ouvert" }
  | { suite: "autreService"; participants: number }
  | { suite: "dejaOuvert" }
  | { suite: "sansService" };

export interface MoteurDAppel {
  rejoindre(roomId: string, anyway: boolean): Promise<Suite>;
  raccrocher(): Promise<void>;
  courant(): Promise<AppelOuvert | null>;
  /** Suit les changements ; rend de quoi arrêter, une fois l'écoute posée. */
  suivre(recevoir: (appel: AppelOuvert | null) => void): Promise<() => void>;
}

/** Ce qu'Alpaga demande avant d'entrer. */
export type Question =
  | { genre: "autreAppel"; roomId: string; autre: string }
  | { genre: "autreService"; roomId: string; participants: number };

export interface EtatDAppel {
  appel: AppelOuvert | null;
  /** Le salon qu'on est en train de rejoindre. */
  enCours: string | null;
  /** Ce qui a empêché d'entrer dans ce salon ; sans raison, son serveur n'a pas d'appel. */
  echec: { roomId: string; raison: string | null } | null;
  question: Question | null;
}

const VIDE: EtatDAppel = { appel: null, enCours: null, echec: null, question: null };

export function creerAppel(moteur: MoteurDAppel) {
  let etat = VIDE;
  let suivi = false;
  const abonnes = new Set<() => void>();
  const dire = (change: Partial<EtatDAppel>) => {
    etat = { ...etat, ...change };
    abonnes.forEach((recevoir) => recevoir());
  };

  /** Ce que le moteur dit de l'appel : l'entrée et la sortie s'annoncent (#1159). */
  const recevoir = (appel: AppelOuvert | null) => {
    const avant = etat.appel;
    dire({ appel });
    if (avant?.joined && !(appel?.joined && appel.roomId === avant.roomId)) announce("Vous avez quitté l’appel");
    if (appel?.joined && !(avant?.joined && avant.roomId === appel.roomId)) {
      const canal = channelById(getState(), appel.roomId);
      announce(canal ? `Vous avez rejoint l’appel de ${channelTitle(canal)}` : "Vous avez rejoint l’appel");
    }
  };

  const rejoindre = async (roomId: string, anyway = false) => {
    if (etat.enCours) return;
    dire({ enCours: roomId, echec: null, question: null });
    try {
      const suite = await moteur.rejoindre(roomId, anyway);
      let question: Question | null = null;
      if (suite.suite === "autreService")
        question = { genre: "autreService", roomId, participants: suite.participants };
      // Sans appel connu ailleurs, c'est une ouverture qui se termine : rien à demander.
      if (suite.suite === "dejaOuvert" && etat.appel && etat.appel.roomId !== roomId)
        question = { genre: "autreAppel", roomId, autre: etat.appel.roomId };
      dire({ question, echec: suite.suite === "sansService" ? { roomId, raison: null } : null });
      if (question) openModal("call-question", roomId);
    } catch (e) {
      dire({ echec: { roomId, raison: errorText(e) } });
    } finally {
      dire({ enCours: null });
    }
  };

  return {
    etat: () => etat,
    abonner(recevoirEtat: () => void) {
      abonnes.add(recevoirEtat);
      return () => void abonnes.delete(recevoirEtat);
    },
    /** Écoute le moteur, une fois. À n'appeler que là où le réglage est allumé. */
    async suivre() {
      if (suivi) return;
      suivi = true;
      let entendu = false;
      try {
        await moteur.suivre((appel) => {
          entendu = true;
          recevoir(appel);
        });
      } catch {
        suivi = false;
        return;
      }
      // Un événement arrivé entre-temps est plus récent que cette réponse.
      const appel = await moteur.courant().catch(() => null);
      if (!entendu) dire({ appel });
    },
    rejoindre,
    /** Ce qui avait empêché d'entrer dans ce salon ne vaut plus. */
    oublier(roomId: string) {
      if (etat.echec?.roomId === roomId) dire({ echec: null });
    },
    /** La réponse à la question posée, quand elle est oui. */
    async confirmer() {
      const question = etat.question;
      if (!question) return;
      closeModal();
      dire({ question: null });
      if (question.genre === "autreService") return rejoindre(question.roomId, true);
      try {
        await moteur.raccrocher();
      } catch (e) {
        return dire({ echec: { roomId: question.roomId, raison: errorText(e) } });
      }
      return rejoindre(question.roomId);
    },
  };
}

export const appel = creerAppel({
  rejoindre: (roomId, anyway) => invoke<Suite>("call_join", { roomId, anyway }),
  raccrocher: () => invoke("call_hang_up"),
  courant: () => invoke<AppelOuvert | null>("call_current"),
  suivre: (recevoir) => listen<AppelOuvert | null>("appel", (event) => recevoir(event.payload)),
});

/** L'état de l'appel. `allume` : le réglage des appels ; éteint, le moteur n'est pas interrogé. */
export function useAppel(allume: boolean): EtatDAppel {
  useEffect(() => {
    if (allume) void appel.suivre();
  }, [allume]);
  return useSyncExternalStore(appel.abonner, appel.etat);
}
