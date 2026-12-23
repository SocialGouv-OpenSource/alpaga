// Parcours d'essai (branche jetable) : posée avant la page du PARC par le port de débogage, elle note
// ce que la page dit du micro, à quelle heure, et quand son chargement finit.
//
// `lent` : la page met ce temps à finir de charger, en millisecondes. Un cadre vide, ouvert en
// écriture et refermé plus tard, retient la fin du chargement ; la page, elle, marche déjà.
// `muette` : la page ne demande pas à la coque pourquoi le micro s'est coupé. C'est le témoin
// (`ouvrir-les-barrieres.mjs` rend `ecoute.js` sensible à cette marque).
(function (lent, muette) {
  "use strict";
  if (window !== window.top) return;
  window.__essaiMuette = muette;
  var textes = [];
  var cadre = null;
  function regarder() {
    var lu = (document.getElementById("etat") || { textContent: "" }).textContent.replace(/\s+/g, " ").trim();
    if (lu && (!textes.length || textes[textes.length - 1].texte !== lu)) textes.push({ t: Date.now(), texte: lu });
    if (lent && !cadre && document.body) {
      cadre = document.body.appendChild(document.createElement("iframe"));
      cadre.hidden = true;
      cadre.contentDocument.open();
      setTimeout(function () {
        cadre.contentDocument.close();
      }, lent);
    }
  }
  new MutationObserver(regarder).observe(document, { childList: true, subtree: true, characterData: true });
  window.__essaiRetour = function () {
    var fin = performance.getEntriesByType("navigation")[0].loadEventEnd;
    return { textes: textes, debut: performance.timeOrigin, charge: fin ? performance.timeOrigin + fin : 0 };
  };
})
