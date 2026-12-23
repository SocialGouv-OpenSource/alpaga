// Le réglage des intégrations, une case par intégration que ce poste peut
// voir. Le moteur en donne la liste, la garde, et refuse tout ce qui est éteint
// (`src-tauri/src/coque/reglage.rs`) ; ici, la page s'en tient à ce qu'il dit : si tout est
// éteint, elle ne monte pas la barre d'onglets.

import { invoke } from "@tauri-apps/api/core";
import { useSyncExternalStore } from "react";
import { isTauri } from "../lib/links";

/** Une case des réglages, telle que le moteur la donne. */
export interface CaseReglage {
  /** Clé de l'intégration : « notes ». */
  cle: string;
  titre: string;
  description: string;
  actif: boolean;
  /** Le titre de son onglet, si elle est allumée et s'ouvre seule. */
  onglet?: string | null;
}

export interface MoteurDuReglage {
  lire(): Promise<CaseReglage[]>;
  regler(cle: string, actif: boolean): Promise<void>;
}

/** Tant que le moteur n'a rien dit, et hors de l'app : aucune case, tout est éteint. */
const RIEN: CaseReglage[] = [];

/** Le réglage, tel que la page le connaît : lu au moteur, puis suivi. */
export function creerReglage(moteur: MoteurDuReglage) {
  let cases = RIEN;
  const suivis = new Set<() => void>();
  const dire = (next: CaseReglage[]) => {
    cases = next;
    suivis.forEach((recevoir) => recevoir());
  };
  return {
    cases: () => cases,
    actif: (cle: string) => cases.some((c) => c.cle === cle && c.actif),
    /** Une intégration au moins est allumée : il y a une barre à monter. */
    allume: () => cases.some((c) => c.actif),
    suivre(recevoir: () => void) {
      suivis.add(recevoir);
      return () => void suivis.delete(recevoir);
    },
    /** Relit les cases au moteur. Sans réponse, tout reste éteint. */
    async lire() {
      try {
        dire(await moteur.lire());
      } catch {
        dire(RIEN);
      }
    },
    /** Allume ou éteint une intégration. Si le moteur refuse, rien ne change ici. */
    async regler(cle: string, actif: boolean) {
      await moteur.regler(cle, actif);
      // Relues : allumée, une intégration qui s'ouvre seule donne le titre de son onglet.
      dire(await moteur.lire().catch(() => cases.map((c) => (c.cle === cle ? { ...c, actif } : c))));
    },
  };
}

export const reglage = creerReglage({
  lire: () => (isTauri() ? invoke<CaseReglage[]>("coque_reglages") : Promise.resolve(RIEN)),
  regler: (cle, actif) => invoke<void>("coque_regler", { cle, actif }),
});

/** Ouvre l'onglet d'une intégration qui s'ouvre seule, ou le met devant. */
export const ouvrirOnglet = (cle: string) =>
  invoke<void>("coque_ouvrir", { cle, sombre: document.documentElement.dataset.theme === "dark" });

export const useCases = (): CaseReglage[] => useSyncExternalStore(reglage.suivre, reglage.cases, reglage.cases);
