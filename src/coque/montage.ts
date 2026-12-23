// La barre d'onglets n'est montée que si une intégration est allumée dans les
// réglages. Sinon, la page du chat ne charge même pas son code.

import { SIMULEE } from "./moteur";
import { reglage } from "./reglage";

let montee = false;

function monter() {
  if (montee) return;
  montee = true;
  void import("./Coque").then(({ monterCoque }) => monterCoque());
}

/**
 * Monte la barre d'onglets quand une intégration est allumée : au lancement, ou dès qu'une
 * case est cochée. Tout décoché ensuite, la barre reste montée jusqu'au prochain lancement,
 * sans onglet : le moteur les ferme et refuse ses commandes.
 */
export function monterOnglets() {
  // Dans le navigateur, `?onglets` montre la barre simulée, sans moteur.
  if (SIMULEE) return monter();
  reglage.suivre(() => reglage.allume() && monter());
  void reglage.lire();
}
