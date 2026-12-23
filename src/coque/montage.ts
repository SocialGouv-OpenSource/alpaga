// La barre d'onglets n'est montée que si une intégration est allumée dans les
// réglages. Sinon, la page du chat ne charge même pas son code : rien d'ici n'importe
// `moteur.ts`, `simulation.ts` ni `Coque.tsx` directement.

import { isTauri } from "../lib/links";
import { IS_MOBILE } from "../mobile/platform";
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
  // Au téléphone, aucune vue ne peut se poser à côté du chat : le moteur n'est pas interrogé.
  if (IS_MOBILE) return;
  // Dans le navigateur, `?onglets` montre la barre simulée, sans moteur.
  if (!isTauri() && new URLSearchParams(location.search).has("onglets")) return monter();
  reglage.suivre(() => reglage.allume() && monter());
  void reglage.lire();
}
