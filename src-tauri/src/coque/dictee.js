// Pour toute page d'onglet sous Windows : retire la dictée du navigateur, sous ses deux noms, avant
// que la page n'ait rien lu, et dans chacun de ses cadres (`vue/webview2.rs`).
//
// Elle peut envoyer le son à un serveur sans passer par la politique de la page. Une option de
// WebView2 la retire déjà, mais une version à venir pourrait l'ignorer sans rien dire : ce script est
// le second verrou. Sur Mac, WebKit a son propre réglage (`vue/webkit.rs`).
["webkitSpeechRecognition", "SpeechRecognition"].forEach(function (nom) {
  delete window[nom];
});
