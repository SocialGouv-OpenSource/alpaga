// Pas de partage d'écran depuis l'onglet d'appel (#1161), quel que soit l'écran d'appel.
// Posé dans la page avant ses propres scripts.
//
// Dès qu'une page a droit au micro et à la caméra, WebKit lui donne aussi de quoi demander
// l'écran. Cette demande-là n'arrive pas au filtre de la coque : la vue ne la lui transmet
// pas. On retire donc la fonction, plutôt que de compter sur un bouton masqué.
(function () {
  "use strict";
  var MediaDevices = window.MediaDevices;
  if (!MediaDevices) return;
  delete MediaDevices.prototype.getDisplayMedia;
  if ("getDisplayMedia" in MediaDevices.prototype) {
    Object.defineProperty(MediaDevices.prototype, "getDisplayMedia", { value: undefined, writable: false });
  }
})();
