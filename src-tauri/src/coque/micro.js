// Pour un onglet qui n'a droit ni au micro ni à la caméra : sa page n'a pas de quoi les
// demander. Posé avant ses scripts, dans tous ses cadres (voir `vue.rs`).
//
// Sur Mac, WebKit fait d'abord poser la question du micro par le système, au nom d'Alpaga,
// et ne consulte notre filtre qu'après. Un « Refuser » à cette question priverait aussi le
// chat de ses messages vocaux. Ce script évite la question ; il n'est pas la barrière. Un
// cadre qui n'a encore rien chargé lui échappe, et pour de bon si la politique de contenu
// bloque son adresse : là, le filtre refuse, après la question.
(function () {
  "use strict";
  function retirer(type, nom) {
    if (type) delete type.prototype[nom];
  }
  retirer(window.MediaDevices, "getUserMedia");
  // Les anciens noms, si ce moteur les a encore.
  retirer(window.Navigator, "getUserMedia");
  retirer(window.Navigator, "webkitGetUserMedia");
})();
