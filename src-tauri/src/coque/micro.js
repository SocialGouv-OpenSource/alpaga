// Ce que la page d'un onglet peut demander du micro et de la caméra : le type que sa
// déclaration accorde, et rien d'autre. Posé avant ses scripts, dans tous ses cadres, sur
// Mac seulement (voir `vue.rs`).
//
// WebKit laisse le système poser sa question, au nom d'Alpaga, avant de consulter notre
// filtre. Un « Refuser » priverait aussi le chat de ses messages vocaux. Ce script évite la
// question ; il n'est pas la barrière. Il reste un passage à une page qui le chercherait :
// un cadre neuf, atteint par son rang (`window[0]`) avant d'avoir rien chargé. Là, c'est le
// filtre qui refuse, après la question.
//
// `CLE` : la page n'écoute que sur demande (`listens`). Le micro lui reste fermé jusqu'à un
// vrai geste de la personne dans la page, puis l'accord de la coque, donné par un événement
// dont le nom porte cette clé. N'importe quel geste compte : ce script ne sait pas quel
// bouton est celui du micro. Le filtre, lui, suit la coque.
(function (MICRO, CAMERA, CLE) {
  "use strict";
  // Gardés d'avance : la page peut remplacer les siens.
  var appliquer = Reflect.apply;
  var definir = Object.defineProperty;
  var decrire = Object.getOwnPropertyDescriptor;
  var rejeter = Promise.reject.bind(Promise);
  var Erreur = window.DOMException;

  var geste = false;
  var ouvert = MICRO && !CLE;
  if (MICRO && CLE) {
    ["pointerdown", "keydown", "click"].forEach(function (nom) {
      // `isTrusted` ne s'imite pas : un clic fait par un script ne compte pas.
      window.addEventListener(nom, function (event) {
        if (event.isTrusted) geste = true;
      }, true);
    });
    window.addEventListener("alpaga-micro-" + CLE, function () {
      if (geste) ouvert = true;
    }, true);
  }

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
      if ((voulu(audio) && !ouvert) || (voulu(video) && !CAMERA)) {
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
      if (MICRO || CAMERA) {
        definir(appareils, "getUserMedia", {
          value: filtrer(trouve.value),
          enumerable: true,
          configurable: false,
          writable: false,
        });
      } else {
        delete appareils.getUserMedia;
      }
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
})(__MICRO__, __CAMERA__, __CLE__);
