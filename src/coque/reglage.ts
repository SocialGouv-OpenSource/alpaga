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
   * `a-effacer` : de même, et le moteur réessaie de l'effacer.
   */
  etat: "absent" | "garde" | "autre" | "illisible" | "reste" | "a-effacer";
  /** Saisi maintenant, il serait gardé par ce poste, sans compte : à dire avant la saisie. */
  sansCompte?: boolean;
}

export interface MoteurDuReglage {
  lire(secrets: boolean): Promise<CaseReglage[]>;
  regler(cle: string, actif: boolean): Promise<void>;
  /** Garde ce secret, ou l'efface s'il est vide. `pour` : le serveur affiché à la saisie. */
  garder(cle: string, secret: string, pour: string): Promise<void>;
}

/** Cette clé ne sert pas : rien à saisir, on ne peut que l'effacer, même l'intégration éteinte. */
export const queEffacer = (secret: SecretAttendu) => secret.etat === "reste" || secret.etat === "a-effacer";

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
  // Les réponses du moteur peuvent arriver dans le désordre, le trousseau en retient certaines :
  // une lecture plus ancienne que ce qui est montré ne compte plus.
  let derniere = 0;
  let montree = 0;
  const relire = async (secrets: boolean) => {
    const rang = ++derniere;
    const lues = await moteur.lire(secrets);
    if (rang < montree) return;
    montree = rang;
    // Sans les secrets, ce qu'on savait d'eux reste, tant que la case n'a pas changé.
    const su = (c: CaseReglage) => cases.find((avant) => avant.cle === c.cle && avant.actif === c.actif)?.secret;
    dire(secrets ? lues : lues.map((c) => ({ ...c, secret: su(c) })));
  };
  /** Un réglage vient de changer : les lectures parties avant lui ne le connaissent pas. */
  const perimer = () => void (montree = derniere + 1);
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
        await relire(secrets);
      } catch {
        // Une autre lecture a déjà répondu : ce qu'elle a dit reste.
        if (!montree) dire(RIEN);
      }
    },
    /**
     * Allume ou éteint une intégration. Si le moteur refuse, rien ne change ici. N'attend pas le
     * trousseau : le secret attendu, le sien ou celui d'une autre, se montre quand il est lu.
     */
    async regler(cle: string, actif: boolean) {
      await moteur.regler(cle, actif);
      // Relues : allumée, une intégration donne le titre de son onglet, et le secret qu'elle attend.
      perimer();
      await relire(false).catch(() => dire(cases.map((c) => (c.cle === cle ? { ...c, actif, secret: null } : c))));
      void relire(true).catch(() => {});
    },
    /**
     * Confie un secret au moteur, puis relit ce qu'il en dit. La page n'en garde rien. Le moteur
     * refuse si `pour`, le serveur affiché, n'est plus celui de la configuration.
     */
    async garder(cle: string, secret: string, pour: string) {
      try {
        await moteur.garder(cle, secret, pour);
      } finally {
        // Même après un échec, qui peut n'être qu'à moitié : la clé effacée, pas les données.
        perimer();
        await relire(true).catch(() => {});
      }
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
