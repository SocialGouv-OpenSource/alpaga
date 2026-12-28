// Le pont entre l'écran d'appel et Alpaga (#1161), posé dans la page de l'onglet avant ses
// propres scripts (voir `appel.rs`).
//
// Un écran d'appel de Matrix parle à l'app qui l'embarque par l'« API des widgets » : des
// `postMessage` à sa page parente. Ici il n'y a pas de page parente : la page s'écrit à
// elle-même. Ce script passe ses messages au moteur, par le seul canal de cette vue
// (`window.ipc`), et le moteur lui répond par `window.postMessage`.
(function () {
  "use strict";
  if (window.__alpagaAppel) return;
  window.__alpagaAppel = true;

  var rang = 0;

  function dire(genre, numero, contenu) {
    try {
      window.ipc.postMessage(JSON.stringify({ genre: genre, rang: numero, contenu: contenu }));
    } catch (e) {
      // Sans moteur, la page ne peut rien : elle affichera son erreur.
    }
  }

  // Un serveur refusé par la politique de contenu : la directive et le serveur, jamais
  // l'adresse entière, qui peut porter un jeton. Une fois par serveur.
  var refus = {};
  document.addEventListener("securitypolicyviolation", function (event) {
    var serveur;
    try {
      var adresse = new URL(event.blockedURI);
      serveur = adresse.protocol + "//" + adresse.host;
    } catch (e) {
      return;
    }
    var ligne = String(event.effectiveDirective || "").split(" ")[0] + " " + serveur;
    if (refus[ligne]) return;
    refus[ligne] = true;
    dire("refus", 0, ligne);
  });

  // La page vise l'origine de sa « page parente », lue dans son adresse. Pour une adresse à
  // schéma propre, cette origine peut valoir « null », et le message serait perdu. La
  // fenêtre visée est toujours celle-ci : on vise « * ».
  var envoyer = window.postMessage;
  window.postMessage = function (message, cible, transfert) {
    if (cible && typeof cible === "object" && !Array.isArray(cible)) {
      return envoyer.call(window, message, Object.assign({}, cible, { targetOrigin: "*" }));
    }
    return transfert === undefined ? envoyer.call(window, message, "*") : envoyer.call(window, message, "*", transfert);
  };

  // Ce que la page émet : ses demandes (`fromWidget`) et ses réponses à celles de l'app
  // (`toWidget`). Le reste vient du moteur, et lui reviendrait.
  window.addEventListener("message", function (event) {
    // Notre propre fenêtre seulement : un cadre posé dans la page ne parle pas au moteur.
    if (event.source !== window) return;
    var data = event.data;
    if (!data || typeof data !== "object" || !data.action || !data.requestId) return;
    var emis = (data.api === "fromWidget" && !data.response) || (data.api === "toWidget" && !!data.response);
    if (!emis) return;
    // Une réponse recopie la demande du moteur, qui peut porter tout l'état du salon. Le pilote
    // ne la relit pas, mais exige le champ.
    var envoi = data.api === "toWidget" ? Object.assign({}, data, { data: {} }) : data;
    var contenu;
    try {
      contenu = JSON.stringify(envoi);
    } catch (e) {
      return;
    }
    dire("widget", rang++, contenu);
  });
})();
