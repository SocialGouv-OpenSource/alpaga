// Ce que la barre d'onglets demande au moteur (`src-tauri/src/coque.rs`).
// Dans le navigateur, `?onglets` le remplace par une simulation (`simulation.ts`), pour les
// maquettes, les captures et les essais au clavier.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { isTauri } from "../lib/links";
import { type EtatCoque, SANS_ONGLET, type Suite } from "./onglets";
import { type Simulation, creerSimulation, scenarioDe } from "./simulation";

export interface Moteur {
  etat(): Promise<EtatCoque>;
  /** Suit les changements d'onglets ; rend de quoi arrêter. */
  suivre(recevoir: (etat: EtatCoque) => void): () => void;
  activer(onglet: string): void;
  /** Ferme l'onglet : son intégration finit d'abord (elle arrête ce qu'elle a en cours). */
  fermer(onglet: string): void;
  epingler(onglet: string, epingle: boolean): void;
  /** Une action de l'état vide. `sombre` : le thème du chat, pour la page qui s'ouvrirait. */
  agir(onglet: string, action: string, sombre: boolean): Promise<Suite>;
  /** Bas de la barre et hauteur de la page, dans les unités de la page. */
  placer(haut: number, page: number): void;
  /** Le focus entre dans la page de l'onglet devant. */
  entrer(): void;
  /** Un choix de la barre des menus qui s'adresse au chat. */
  menu(recevoir: () => void): () => void;
  /** Le chat demande l'attention : rappel à échéance, information du moteur, vérification d'un appareil. */
  attention(recevoir: () => void): () => void;
  /** La page d'un onglet rend le focus à la barre : Maj+Tab à son début, Tab à sa fin. */
  retour(recevoir: (bout: "debut" | "fin") => void): () => void;
}

/** Suit un événement du moteur ; rend de quoi arrêter. */
function ecouter<T>(evenement: string, recevoir: (charge: T) => void): () => void {
  const stop = listen<T>(evenement, (event) => recevoir(event.payload));
  return () => void stop.then((off) => off());
}

const reel: Moteur = {
  // Réglage éteint, le moteur refuse : il n'y a pas de barre.
  etat: () => invoke<EtatCoque>("coque_etat").catch(() => SANS_ONGLET),
  suivre: (recevoir) => ecouter<EtatCoque>("coque", recevoir),
  activer: (onglet) => void invoke("coque_activer", { onglet }).catch(() => {}),
  fermer: (onglet) => void invoke("coque_fermer", { onglet }).catch(() => {}),
  epingler: (onglet, epingle) => void invoke("coque_epingler", { onglet, epingle }).catch(() => {}),
  agir: (onglet, action, sombre) => invoke<Suite>("coque_agir", { onglet, action, sombre }),
  placer: (haut, page) => void invoke("coque_placer", { haut, page }).catch(() => {}),
  entrer: () => void invoke("coque_entrer").catch(() => {}),
  menu: (recevoir) => ecouter("menu", recevoir),
  // Les événements du chat qui demandent la personne. La barre les écoute à côté du chat,
  // sans rien y changer : un rappel à échéance, une information du moteur, et la demande de
  // vérification d'un appareil, envoyée ou reçue (son début seulement, pas ses étapes).
  attention(recevoir) {
    const stops = [
      ecouter("reminder-due", recevoir),
      ecouter("notice", recevoir),
      ecouter<{ stage?: string } | null>(
        "verification",
        (etape) => (etape?.stage === "requested" || etape?.stage === "received") && recevoir(),
      ),
    ];
    return () => stops.forEach((stop) => stop());
  },
  retour: (recevoir) => ecouter<"debut" | "fin">("coque-focus", recevoir),
};

function simule(simulation: Simulation): Moteur {
  return {
    etat: () => Promise.resolve(simulation.etat()),
    suivre: simulation.suivre,
    activer: simulation.activer,
    fermer: simulation.fermer,
    epingler: simulation.epingler,
    agir: (onglet, action) => simulation.agir(onglet, action),
    placer: () => {},
    entrer: () => document.querySelector<HTMLElement>(".coque-simulation button")?.focus(),
    menu: () => () => {},
    attention: simulation.attention,
    retour: simulation.retour,
  };
}

// Hors d'une page (essais de la logique) : pas d'adresse, pas de simulation.
const scenario = isTauri() || typeof location === "undefined" ? null : scenarioDe(location.search);

/** La barre simulée dans le navigateur (`?onglets`), ou rien dans l'app. */
export const simulation: Simulation | null = scenario ? creerSimulation(scenario) : null;
export const SIMULEE = simulation !== null;
export const SCENARIO = scenario;

export const moteur: Moteur = simulation ? simule(simulation) : reel;
