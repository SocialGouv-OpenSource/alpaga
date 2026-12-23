// Pour la page d'un onglet qui a droit au micro ou à la caméra, mais pas aux deux : elle ne
// demande que le type accordé. Posé avant ses scripts, dans tous ses cadres, sur Mac seulement
// (voir `vue.rs`). Une page qui n'a droit à rien n'en a pas besoin : WebKit lui retire tout
// (`vue/webkit.rs`). Il n'a pas de réglage pour l'un sans l'autre.
//
// WebKit laisse le système poser sa question, au nom d'Alpaga, avant de consulter notre
// filtre. Un « Refuser » priverait aussi le chat de ses messages vocaux. Ce script évite la
// question ; il n'est pas la barrière. Il reste un passage à une page qui le chercherait :
// un cadre neuf, atteint par son rang (`window[0]`) avant d'avoir rien chargé, ou dont la
// politique de contenu bloque l'adresse. Là, c'est le filtre qui refuse, après la question.
(function (MICRO, CAMERA) {
  "use strict";
  // Gardés d'avance : la page peut remplacer les siens.
  var appliquer = Reflect.apply;
  var definir = Object.defineProperty;
  var decrire = Object.getOwnPropertyDescriptor;
  var rejeter = Promise.reject.bind(Promise);
  var Erreur = window.DOMException;

  // Comme le moteur les lit : tout ce qui n'est ni absent ni `false` est une demande.
  function voulu(valeur) {
    return valeur !== undefined && valeur !== false;
  }

  function filtrer(origine) {
    return function getUserMedia(contraintes) {
      var audio, video;
      try {
        // Lues une seule fois : c'est cette lecture qui part au moteur.
        if (contraintes) {
          audio = contraintes.audio;
          video = contraintes.video;
        }
      } catch (e) {
        return rejeter(e);
      }
      if ((voulu(audio) && !MICRO) || (voulu(video) && !CAMERA)) {
        return rejeter(new Erreur("Cet onglet n’y a pas droit.", "NotAllowedError"));
      }
      return appliquer(origine, this, [{ audio: audio, video: video }]);
    };
  }

  // Une fenêtre : celle de la page, ou celle d'un de ses cadres.
  function fermer(fenetre) {
    // Les anciens noms, si ce moteur les a encore.
    if (fenetre.Navigator) {
      delete fenetre.Navigator.prototype.getUserMedia;
      delete fenetre.Navigator.prototype.webkitGetUserMedia;
    }
    var appareils = fenetre.MediaDevices && fenetre.MediaDevices.prototype;
    var trouve = appareils && decrire(appareils, "getUserMedia");
    if (trouve && trouve.configurable) {
      definir(appareils, "getUserMedia", {
        value: filtrer(trouve.value),
        enumerable: true,
        configurable: false,
        writable: false,
      });
    }
    ["HTMLIFrameElement", "HTMLFrameElement", "HTMLObjectElement", "HTMLEmbedElement"].forEach(function (nom) {
      if (fenetre[nom]) surveiller(fenetre[nom].prototype);
    });
  }

  // Un cadre neuf n'a pas encore ce script : il est fermé quand la page le regarde.
  function surveiller(cadre) {
    ["contentWindow", "contentDocument"].forEach(function (nom) {
      var trouve = decrire(cadre, nom);
      if (!trouve || !trouve.configurable) return;
      definir(cadre, nom, {
        get: function () {
          var vu = appliquer(trouve.get, this, []);
          try {
            var fenetre = nom === "contentWindow" ? vu : vu && vu.defaultView;
            if (fenetre) fermer(fenetre);
          } catch (e) {
            // D'une autre origine : la page n'y touche pas non plus.
          }
          return vu;
        },
        enumerable: true,
        configurable: false,
      });
    });
  }

  fermer(window);
})(__MICRO__, __CAMERA__);
