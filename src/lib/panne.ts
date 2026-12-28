/**
 * Ce que l’app dit quand la synchronisation reste en panne (#563, #1544). Appareil sans réseau,
 * ou serveur Tchap qui ne répond pas : l’agent n’a pas la même chose à faire.
 */
export type SyncDown = "reseau" | "serveur";

/** Le système ne connaît aucun réseau. L’inverse ne prouve rien : on accuse alors le serveur muet. */
export const syncDownCause = (): SyncDown => (navigator.onLine === false ? "reseau" : "serveur");

/** Bandeau de l’app ouverte. */
export const DOWN_BANNER: Record<SyncDown, string> = {
  reseau:
    "Pas de réseau : les nouveaux messages n’arrivent plus. Vérifiez la connexion de votre appareil, Alpaga reprendra de lui-même.",
  serveur: "Connexion au serveur Tchap perdue : les nouveaux messages n’arrivent plus. Alpaga réessaie de lui-même.",
};

/** Écran d’attente du lancement, tant que l’app ignore s’il faut la clé de récupération. */
export const DOWN_WAITING: Record<SyncDown, string> = {
  reseau: "Pas de réseau. Vérifiez la connexion de votre appareil : Alpaga s’ouvrira à son retour.",
  serveur: "Le serveur Tchap ne répond pas. Alpaga réessaie de lui-même et s’ouvrira à son retour.",
};
