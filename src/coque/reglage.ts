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
  /** Le secret que sa source attend sur ce poste, ou y a laissé, si on l'a demandé (`lire`). */
  secret?: SecretAttendu | null;
}

/** Un secret, sans sa valeur : elle ne revient jamais du moteur. */
export interface SecretAttendu {
  libelle: string;
  /** Le serveur qui le recevra, et lui seul. */
  pour: string;
  /**
   * `autre` : gardé pour un autre serveur, il ne sera pas envoyé à celui-ci. `reste` : il ne
   * sert pas ou plus (intégration éteinte, configuration retirée), on ne peut que l'effacer.
   */
  etat: "absent" | "garde" | "autre" | "illisible" | "reste";
}

export interface MoteurDuReglage {
  lire(secrets: boolean): Promise<CaseReglage[]>;
  regler(cle: string, actif: boolean): Promise<void>;
  /** Garde ce secret, ou l'efface s'il est vide. `pour` : le serveur affiché à la saisie. */
  garder(cle: string, secret: string, pour: string): Promise<void>;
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
    /**
     * Relit les cases au moteur. Sans réponse, tout reste éteint. `secrets` : dire aussi le
     * secret que chacune attend. Seule la page des réglages en a besoin : au lancement, le
     * trousseau du système n'est pas ouvert pour cela.
     */
    async lire(secrets = false) {
      try {
        dire(await moteur.lire(secrets));
      } catch {
        dire(RIEN);
      }
    },
    /** Allume ou éteint une intégration. Si le moteur refuse, rien ne change ici. */
    async regler(cle: string, actif: boolean) {
      await moteur.regler(cle, actif);
      // Relues : allumée, une intégration donne le titre de son onglet, et le secret qu'elle attend.
      dire(await moteur.lire(true).catch(() => cases.map((c) => (c.cle === cle ? { ...c, actif } : c))));
    },
    /**
     * Confie un secret au moteur, puis relit ce qu'il en dit. La page n'en garde rien. Le moteur
     * refuse si `pour`, le serveur affiché, n'est plus celui de la configuration.
     */
    async garder(cle: string, secret: string, pour: string) {
      try {
        await moteur.garder(cle, secret, pour);
      } catch (e) {
        // Un échec peut n'être qu'à moitié : la clé effacée, pas les données. Ce qui se voit est relu.
        await moteur.lire(true).then(dire, () => {});
        throw e;
      }
      dire(await moteur.lire(true));
    },
  };
}

export const reglage = creerReglage({
  lire(secrets) {
    if (!isTauri()) return Promise.resolve(RIEN);
    return secrets ? invoke<CaseReglage[]>("coque_reglages", { secrets }) : invoke<CaseReglage[]>("coque_reglages");
  },
  regler: (cle, actif) => invoke<void>("coque_regler", { cle, actif }),
  garder: (cle, secret, pour) => invoke<void>("coque_regler", { cle, secret, pour }),
});

/** Ouvre l'onglet d'une intégration qui s'ouvre seule, ou le met devant. */
export const ouvrirOnglet = (cle: string) =>
  invoke<void>("coque_ouvrir", { cle, sombre: document.documentElement.dataset.theme === "dark" });

export const useCases = (): CaseReglage[] => useSyncExternalStore(reglage.suivre, reglage.cases, reglage.cases);
