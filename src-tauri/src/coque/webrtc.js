// Pour une page d'onglet qui n'a aucun réseau, sous Windows : retire de quoi ouvrir une connexion
// WebRTC, sous ses deux noms, avant que la page n'ait rien lu, et dans chacun de ses cadres
// (`vue/webview2.rs`).
//
// La politique de la page lui ferme le réseau (`connect-src`), mais WebRTC n'y est pas soumis. Sur Mac,
// WebKit a son propre réglage (`vue/webkit.rs`).
["RTCPeerConnection", "webkitRTCPeerConnection"].forEach(function (nom) {
  delete window[nom];
});
