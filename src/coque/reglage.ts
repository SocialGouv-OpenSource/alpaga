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
  /** Le secret qu'elle attend sur ce poste. Sa valeur ne revient jamais du moteur. */
  secret?: SecretAttendu | null;
}

export interface SecretAttendu {
  libelle: string;
  /** Le serveur qui le recevra, et lui seul. */
  pour: string;
  /** `autre` : gardé pour un autre serveur, il ne sera pas envoyé à celui-ci. */
  etat: "absent" | "garde" | "autre" | "illisible";
}

export interface MoteurDuReglage {
  lire(): Promise<CaseReglage[]>;
  regler(cle: string, actif: boolean): Promise<void>;
  /** Garde ce secret, ou l'efface s'il est vide. */
  garder(cle: string, secret: string): Promise<void>;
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
      // Relues : allumée, elle peut attendre un secret.
      dire(await moteur.lire().catch(() => cases.map((c) => (c.cle === cle ? { ...c, actif } : c))));
    },
    /** Confie un secret au moteur, puis relit ce qu'il en dit. La page n'en garde rien. */
    async garder(cle: string, secret: string) {
      await moteur.garder(cle, secret);
      dire(await moteur.lire());
    },
  };
}

export const reglage = creerReglage({
  lire: () => (isTauri() ? invoke<CaseReglage[]>("coque_reglages") : Promise.resolve(RIEN)),
  regler: (cle, actif) => invoke<void>("coque_regler", { cle, actif }),
  garder: (cle, secret) => invoke<void>("coque_regler", { cle, secret }),
});

/** Ouvre l'onglet d'une intégration qui s'ouvre seule, ou le met devant. */
export const ouvrirOnglet = (cle: string) =>
  invoke<void>("coque_ouvrir", { cle, sombre: document.documentElement.dataset.theme === "dark" });

export const useCases = (): CaseReglage[] => useSyncExternalStore(reglage.suivre, reglage.cases);

/** Vrai quand cette intégration est allumée dans les réglages. */
export const useIntegrationActive = (cle: string): boolean =>
  useSyncExternalStore(reglage.suivre, () => reglage.actif(cle));
