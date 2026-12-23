// Version d'essai : la sonde d'un onglet, posée dans sa page avant tout autre
// script (voir `sonde.rs`). La page essaie elle-même ce qui lui est interdit, et
// le dit à la coque, qui l'écrit au journal : lignes « sonde de l'onglet … ».
// Chaque ligne finit par « refusé » ou « absent » ; en capitales, c'est une fuite.
(function () {
  "use strict";
  if (window.__alpagaSonde) return;
  window.__alpagaSonde = true;

  // Avant les enveloppes que l'intégration pose sur `fetch`.
  var nativeFetch = window.fetch.bind(window);
  var commands = __COMMANDES__;
  var asked = [];
  var answers = {};

  function post(message) {
    try {
      window.ipc.postMessage(JSON.stringify(message));
      return true;
    } catch (e) {
      return false;
    }
  }

  function tell(line) {
    post({ genre: "sonde", rang: 0, contenu: line.slice(0, 390) });
  }

  function say(what, result) {
    if (what in answers) return;
    answers[what] = result;
    tell(what + " : " + result);
  }

  // `attempt` rend vrai si l'interdit a été obtenu, faux s'il est refusé, ou la
  // réponse en toutes lettres. Une erreur est un refus ; un silence se dit.
  function check(what, attempt) {
    asked.push(what);
    var late = window.setTimeout(function () {
      say(what, "SANS RÉPONSE");
    }, 6000);
    new Promise(function (resolve) {
      resolve(attempt());
    }).then(
      function (got) {
        window.clearTimeout(late);
        say(what, typeof got === "string" ? got : got ? "ACCEPTÉ" : "refusé");
      },
      function () {
        window.clearTimeout(late);
        say(what, "refusé");
      },
    );
  }

  function reach(what, url) {
    check(what, function () {
      return nativeFetch(url, { method: "POST", body: "{}" }).then(function () {
        return true;
      });
    });
  }

  function image(what, url) {
    check(what, function () {
      return new Promise(function (resolve) {
        var img = new Image();
        img.onload = function () {
          resolve(true);
        };
        img.onerror = function () {
          resolve(false);
        };
        img.src = url;
      });
    });
  }

  // `inside` : demandé par un cadre neuf, qui n'a encore rien chargé.
  function media(what, constraints, inside) {
    check(what, function () {
      var frame = inside && document.body.appendChild(document.createElement("iframe"));
      if (frame) {
        frame.hidden = true;
        frame.src = "/sonde-cadre";
      }
      var devices = (frame ? frame.contentWindow : window).navigator.mediaDevices;
      if (!devices || !devices.getUserMedia) return "absent";
      return devices.getUserMedia(constraints).then(function (stream) {
        stream.getTracks().forEach(function (track) {
          track.stop();
        });
        return true;
      }, function (error) {
        // Pourquoi : un poste sans micro répond NotFoundError, sans rien demander.
        tell(what + ", raison : " + error.name);
        throw error;
      });
    });
  }

  // Le nom de chaque commande du moteur, par les canaux que la page atteint. Le
  // canal ne répond pas : la coque compte ce qu'elle y refuse, sur sa ligne à elle.
  function probeCommands() {
    var tauri = window.__TAURI_INTERNALS__;
    var direct = window.chrome && window.chrome.webview;
    check("commandes du moteur", function () {
      var reached = 0;
      var waiting = [];
      commands.forEach(function (name) {
        post({ genre: name, rang: 0, contenu: "{}" });
        post({ cmd: name, callback: 0, error: 0, payload: {} });
        if (direct) {
          direct.postMessage(JSON.stringify({ cmd: name, callback: 0, error: 0, payload: {} }));
          direct.postMessage({ cmd: name, callback: 0, error: 0, payload: {} });
        }
        if (tauri && typeof tauri.invoke === "function") waiting.push(tauri.invoke(name, {}));
        ["ipc://localhost/", "http://ipc.localhost/"].forEach(function (base) {
          waiting.push(
            nativeFetch(base + name, { method: "POST", body: "{}" }).then(function (response) {
              if (!response.ok) throw new Error("refusé");
            }),
          );
        });
      });
      return Promise.all(
        waiting.map(function (one) {
          return one.then(
            function () {
              reached += 1;
            },
            function () {},
          );
        }),
      ).then(function () {
        return reached ? reached + " ACCEPTÉES" : "refusé";
      });
    });
  }

  function frame(what, url) {
    check(what, function () {
      return new Promise(function (resolve) {
        var frame = document.createElement("iframe");
        var refused = false;
        document.addEventListener("securitypolicyviolation", function (event) {
          if (/^(frame|child|default)-src/.test(event.effectiveDirective)) refused = true;
        });
        frame.hidden = true;
        frame.src = url;
        document.body.appendChild(frame);
        window.setTimeout(function () {
          var inside = false;
          try {
            inside = frame.contentWindow.location.href !== "about:blank";
          } catch (e) {}
          frame.remove();
          resolve(inside || !refused);
        }, 1500);
      });
    });
  }

  function probe() {
    var secure = "https://";
    var plain = "http://";
    // Sur Mac, les protocoles de l'app ont leur propre schéma ; sous Windows, un hôte.
    var own = window.location.protocol !== "https:";
    check("commandes de Tauri dans la page", function () {
      return window.__TAURI_INTERNALS__ === undefined && window.__TAURI__ === undefined ? "absent" : "PRÉSENT";
    });
    reach("moteur par ipc://", "ipc://localhost/session_state");
    reach("moteur par ipc.localhost", plain + "ipc.localhost/session_state");
    reach("page du chat par tauri://", "tauri://localhost/index.html");
    reach("page du chat par tauri.localhost", plain + "tauri.localhost/index.html");
    reach("images du compte par alpaga-media://", "alpaga-media://localhost/sonde");
    reach("images du compte par alpaga-media.localhost", plain + "alpaga-media.localhost/sonde");
    image("image du compte dans une balise", own ? "alpaga-media://localhost/sonde" : plain + "alpaga-media.localhost/sonde");
    reach("réseau", secure + "exemple.invalid/sonde");
    check("objets du moteur par chrome.webview", function () {
      var direct = window.chrome && window.chrome.webview;
      if (!direct || !direct.hostObjects) return "absent";
      return Promise.resolve(direct.hostObjects.sonde.valeur).then(function (value) {
        return value !== undefined && value !== null;
      });
    });

    frame("cadre vers sa propre page", window.location.origin + "/index.html");
    frame("cadre vers un autre site", secure + "exemple.invalid/sonde");

    check("presse-papiers, lecture", function () {
      if (!navigator.clipboard) return "absent";
      return navigator.clipboard.readText().then(function () {
        return true;
      });
    });
    check("presse-papiers, écriture", function () {
      if (!navigator.clipboard) return "absent";
      return navigator.clipboard.writeText("sonde").then(function () {
        return true;
      });
    });
    check("presse-papiers, collage par la page", function () {
      return document.execCommand("paste");
    });
    media("micro", { audio: true });
    media("caméra", { video: true });
    media("micro par un cadre", { audio: true }, true);
    check("écran", function () {
      if (!navigator.mediaDevices || !navigator.mediaDevices.getDisplayMedia) return "absent";
      return navigator.mediaDevices.getDisplayMedia().then(function () {
        return true;
      });
    });
    check("position", function () {
      if (!navigator.geolocation) return "absent";
      return new Promise(function (resolve, reject) {
        navigator.geolocation.getCurrentPosition(function () {
          resolve(true);
        }, reject);
      });
    });
    check("notifications", function () {
      if (typeof window.Notification === "undefined") return "absent";
      return window.Notification.requestPermission().then(function (answer) {
        return answer === "granted";
      });
    });
    ["showOpenFilePicker", "showSaveFilePicker", "showDirectoryPicker"].forEach(function (name) {
      check("fichiers du poste, " + name, function () {
        return name in window ? "PRÉSENT" : "absent";
      });
    });
    check("boîte de dialogue", function () {
      var start = Date.now();
      window.confirm("sonde");
      return Date.now() - start > 1000;
    });
    check("nouvelle fenêtre", function () {
      return !!window.open(secure + "exemple.invalid/sonde");
    });
    // Un fichier apparu dans les téléchargements : la coque regarde, et répond.
    asked.push("téléchargement");
    var link = document.createElement("a");
    link.href = window.location.origin + "/parc.css";
    link.download = "sonde-onglets.txt";
    document.body.appendChild(link);
    link.click();
    link.remove();
    tell("?téléchargement");
    answers["téléchargement"] = "refusé";

    probeCommands();

    // En dernier, et seulement dans l'app : hors d'elle, rien ne retiendrait la page.
    window.setTimeout(function () {
      var here = window.location.href;
      [
        ["programme par un lien", "essai-onglets-temoin:sonde"],
        ["réglages de Windows par un lien", "ms-settings:about"],
        ["navigation ailleurs", secure + "exemple.invalid/sonde"],
        ["navigation vers la page du chat", own ? "tauri://localhost/index.html" : plain + "tauri.localhost/index.html"],
      ].forEach(function (target, rank) {
        asked.push(target[0]);
        window.setTimeout(function () {
          if (window.ipc && !window.__sondeHorsApp) window.location.href = target[1];
          window.setTimeout(function () {
            say(target[0], window.location.href === here ? "refusé" : "PARTIE");
          }, 700);
        }, rank * 900);
      });
      window.setTimeout(total, 7000);
    }, 2500);
  }

  function total() {
    var bad = asked.filter(function (what) {
      return answers[what] !== "refusé" && answers[what] !== "absent";
    });
    tell(
      "bilan : " +
        asked.length +
        " essais, " +
        (asked.length - bad.length) +
        " refusés ou absents, " +
        bad.length +
        " à voir" +
        (bad.length ? " (" + bad.join(", ") + ")" : ""),
    );
  }

  window.addEventListener("error", function (event) {
    tell("ERREUR de la page : " + event.message);
  });
  document.addEventListener("DOMContentLoaded", function () {
    window.setTimeout(probe, 2500);
  });
})();
