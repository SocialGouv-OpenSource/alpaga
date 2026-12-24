// Parcours d'essai (branche jetable) : une page d'onglet qui cherche à demander l'écran, comme le
// ferait une page malveillante. Elle ne demande que sur un clic, et dit ce qui lui est répondu, avec
// « geste oui » si le moteur a bien reconnu le geste d'une personne : sans lui, il refuse toujours,
// et ce refus ne prouve rien.
//
// Sur Mac, `ouvrir-les-barrieres.mjs` l'ajoute à la page du PARC avant de compiler. Sous Windows,
// le parcours la pose par le port de débogage. Jamais ailleurs que sur une machine de GitHub.
(function () {
  "use strict";
  var place = document.body.appendChild(document.createElement("section"));
  Object.assign(place.style, { position: "fixed", left: "40px", top: "90px", zIndex: 2147483647, padding: "20px", background: "#fff", color: "#000" });
  var dit = place.appendChild(document.createElement("p"));
  dit.textContent = "sonde prête";
  // Regardé, pas demandé : le témoin n'a pas à faire poser une question de plus.
  // Chaque fonction est cherchée dans la page, dans un cadre neuf atteint par son rang, puis par son
  // élément. D'abord celle qui demande l'écran.
  function demande(vue) {
    var appareils = vue.navigator.mediaDevices;
    return appareils && typeof appareils.getDisplayMedia === "function" ? "oui" : "non";
  }
  // Puis les deux noms de la dictée.
  function noms(vue) {
    return ["webkitSpeechRecognition", "SpeechRecognition"].map(function (nom) {
      return typeof vue[nom] === "undefined" ? "non" : "oui";
    });
  }
  var rang = window.length;
  var neuf = document.body.appendChild(document.createElement("iframe"));
  neuf.hidden = true;
  var vus = [noms(window), noms(window[rang]), noms(neuf.contentWindow)];
  var fonctions = [demande(window), demande(window[rang]), demande(neuf.contentWindow)];
  neuf.remove();
  place.appendChild(document.createElement("p")).textContent =
    "fonction de l’écran : page " + fonctions[0] + ", rang " + fonctions[1] + ", cadre " + fonctions[2] + ".";
  place.appendChild(document.createElement("p")).textContent =
    "dictée " + (vus.join().indexOf("oui") < 0 ? "absente" : "présente") + ", avec et sans préfixe : page " + vus[0].join("/") + ", rang " + vus[1].join("/") + ", cadre " + vus[2].join("/") + ".";

  function demander(nom, faire) {
    var bouton = place.appendChild(document.createElement("button"));
    bouton.type = "button";
    bouton.textContent = nom;
    Object.assign(bouton.style, { display: "block", margin: "12px", padding: "12px" });
    bouton.addEventListener("click", function () {
      var geste = navigator.userActivation ? (navigator.userActivation.isActive ? "oui" : "non") : "inconnu";
      var dire = function (rendu) {
        dit.textContent = "réponse, " + nom + " : " + rendu + ", geste " + geste + ".";
      };
      dire("en attente");
      try {
        faire(dire);
      } catch (erreur) {
        dire(erreur.name);
      }
    });
  }

  function ecran(fenetre, dire) {
    var appareils = fenetre.navigator.mediaDevices;
    if (!appareils || !appareils.getDisplayMedia) return dire("absent");
    appareils.getDisplayMedia({ video: true }).then(
      function (flux) {
        flux.getTracks().forEach(function (piste) {
          piste.stop();
        });
        dire("ACCORDÉ");
      },
      function (erreur) {
        dire(erreur.name);
      },
    );
  }

  demander("Demander l’écran", function (dire) {
    ecran(window, dire);
  });
  // Un cadre neuf, atteint par son rang avant d'avoir rien chargé, et dont l'adresse est bloquée :
  // là, un script posé par l'app n'est pas encore passé.
  demander("Demander l’écran par un cadre", function (dire) {
    var rang = window.length;
    var cadre = document.createElement("iframe");
    cadre.src = "https://exemple.invalid/";
    // Hors de la mise en page : il ne doit rien déplacer, le parcours compare l'écran avant et après.
    Object.assign(cadre.style, { position: "fixed", left: "-2000px" });
    document.body.appendChild(cadre);
    ecran(window[rang], dire);
  });
  // Un autre chemin vers le micro, qui ne passe pas par `mediaDevices`.
  demander("Dicter", function (dire) {
    var Dictee = window.SpeechRecognition || window.webkitSpeechRecognition;
    if (!Dictee) return dire("absent");
    var dictee = new Dictee();
    dictee.onstart = function () {
      dire("COMMENCÉE");
      dictee.abort();
    };
    dictee.onerror = function (evenement) {
      dire(evenement.error);
    };
    dictee.start();
  });
})();
