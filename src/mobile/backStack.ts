// Bouton Retour d’Android : chaque couche ouverte ajoute une entrée à l’historique de la page ;
// revenir en arrière ferme la couche du dessus. Une couche fermée à l’écran retire la sienne.
//
// `history.go` n’agit qu’un peu plus tard, à l’événement `popstate`. Une couche rouverte avant
// ajoutait son entrée juste avant ce recul, qui l’annulait : le compte des entrées ne valait plus,
// et la fermeture suivante sortait de l’app (#1905). Tant qu’un recul est en route, on ne touche
// donc plus à l’historique ; à son arrivée, on le remet d’accord avec les couches ouvertes. Chaque
// entrée porte son rang : la place dans l’historique se lit, elle ne se devine pas.
//
// Limite sur Android : la WebView saute une entrée ajoutée sans que l’écran ait été touché depuis le
// dernier retour. Une fenêtre découverte par un retour n’est donc fermée par le suivant que si la
// personne a touché l’écran entre les deux ; sinon, l’app passe en arrière-plan, comme avant.

const rank = (state: unknown) => (state as { alpaga?: number } | null)?.alpaga ?? 0;

/** Rang de la page au chargement : rechargée, elle garde les entrées d’avant. */
const base = rank(history.state);
/** Entrées des couches, derrière la page. */
let place = 0;
/** Couches ouvertes : ce que `place` doit valoir. */
let wanted = 0;
/** Où mène le recul en route ; `null` : aucun. */
let going: number | null = null;

function settle() {
  if (going !== null) return;
  for (; place < wanted; place++) history.pushState({ alpaga: base + place + 1 }, "");
  if (place > wanted) {
    going = wanted;
    history.go(wanted - place);
  }
}

/** Le nombre de couches ouvertes a changé. */
export function setLayers(count: number) {
  wanted = count;
  settle();
}

/** Suit les retours en arrière : `closeTop` ferme la couche du dessus. Rend de quoi arrêter. */
export function watchBack(closeTop: () => void): () => void {
  const onPop = (e: PopStateEvent) => {
    const expected = going ?? place;
    going = null;
    place = Math.max(0, rank(e.state) - base);
    // Plus bas que prévu : un retour de la personne.
    for (let left = expected - place; left > 0; left--) closeTop();
    // Ce qui s’est ouvert ou fermé pendant notre recul a maintenant son entrée. Après un retour de
    // la personne, on laisse la couche se fermer d’abord : elle peut en découvrir une autre.
    if (place < expected) setTimeout(settle);
    else settle();
  };
  window.addEventListener("popstate", onPop);
  return () => window.removeEventListener("popstate", onPop);
}
