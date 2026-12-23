// La part de la coque dans la page d'un onglet, posée avant tout autre script
// (voir `coque.rs`). Une seule chose : rendre le focus à la barre d'onglets.
//
// La page d'un onglet est une vue à part de celle du chat, où est la barre. Sans
// ce script, Tab et Maj+Tab tourneraient en rond dans la page. Maj+Tab sur son
// premier arrêt ramène à la fin de la barre ; Tab sur son dernier, à son début.
// Le message part par le genre de la coque, qui ne porte que ces deux mots.
(function () {
  "use strict";
  if (window.__alpagaCoque) return;
  window.__alpagaCoque = true;

  var ARRETS = 'a[href], button, input, select, textarea, summary, iframe, [tabindex], [contenteditable="true"]';

  function arrets() {
    return Array.prototype.filter.call(document.querySelectorAll(ARRETS), function (el) {
      if (el.tabIndex < 0 || el.disabled) return false;
      if (el.closest("[inert], [aria-hidden='true']")) return false;
      return el.getClientRects().length > 0;
    });
  }

  // Tout l'écran : la barre n'est pas là pour recevoir le focus. Il tourne dans la page.
  var plein = false;
  window.addEventListener("alpaga-plein-ecran", function (event) {
    plein = event.detail === true;
  });

  function rendre(bout) {
    try {
      window.ipc.postMessage(JSON.stringify({ genre: "coque", rang: 0, contenu: bout }));
      return true;
    } catch (e) {
      return false;
    }
  }

  // En dernier, à la remontée : une page qui retient elle-même le focus (une
  // fenêtre modale) a déjà pris la touche.
  window.addEventListener("keydown", function (event) {
    // Option+Tab compte aussi : sur Mac, c'est lui qui atteint les boutons quand la
    // « navigation au clavier » du système est coupée.
    if (event.key !== "Tab" || event.defaultPrevented || event.ctrlKey || event.metaKey) return;
    // Une fenêtre modale garde le focus pour elle.
    if (document.querySelector('dialog:modal, [aria-modal="true"]')) return;
    var liste = arrets();
    var ici = document.activeElement;
    var nullePart = !ici || ici === document.body || ici === document.documentElement;
    var auDebut = liste.length === 0 || nullePart || ici === liste[0];
    var aLaFin = liste.length === 0 || ici === liste[liste.length - 1];
    if (event.shiftKey ? !auDebut : !aLaFin) return;
    if (plein) {
      event.preventDefault();
      if (liste.length) liste[event.shiftKey ? liste.length - 1 : 0].focus();
      return;
    }
    if (rendre(event.shiftKey ? "debut" : "fin")) event.preventDefault();
  });
})();
