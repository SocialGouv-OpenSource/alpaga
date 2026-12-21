// Essai d'appel : le pont entre Element Call et Alpaga, posé dans la page de la
// fenêtre d'appel avant ses propres scripts (voir `appel.rs`).
//
// Element Call parle à l'app qui l'embarque par `postMessage`, comme à une page
// parente. Ici, il n'y a pas de page parente : la page s'écrit à elle-même. Ce
// script transmet ses messages au moteur, par la seule commande ouverte à cette
// fenêtre, et le moteur lui répond par `window.postMessage`.
(function () {
  "use strict";
  if (window.__alpagaAppel) return;
  window.__alpagaAppel = true;

  var COMMAND = "appel_message";
  var rank = 0;

  function tell(genre, rang, contenu) {
    try {
      var tauri = window.__TAURI_INTERNALS__;
      if (!tauri || !tauri.invoke) return;
      tauri.invoke(COMMAND, { genre: genre, rang: rang, contenu: contenu }).catch(function () {});
    } catch (e) {
      // Sans moteur, la page ne peut rien : elle affichera son erreur.
    }
  }

  // ---------------------------------------------------------------- journal
  // Ce qui aide à comprendre un échec, sans le contenu des messages : erreurs
  // de la page, refus de la CSP, serveurs contactés, accès au micro.

  function text(value) {
    if (typeof value === "string") return value;
    if (value instanceof Error) return value.name + " : " + value.message;
    if (value && typeof value === "object") {
      if (typeof value.message === "string") return (value.name || "objet") + " : " + value.message;
      try {
        return JSON.stringify(value).slice(0, 300);
      } catch (e) {
        return "[objet]";
      }
    }
    return String(value);
  }

  function log(kind, parts) {
    var line = kind + " | " + Array.prototype.map.call(parts, text).join(" ");
    tell("journal", 0, line.slice(0, 700));
  }

  function host(url) {
    try {
      var parsed = new URL(url, window.location.href);
      return parsed.protocol + "//" + parsed.host;
    } catch (e) {
      return "?";
    }
  }

  ["warn", "error"].forEach(function (level) {
    var original = console[level];
    console[level] = function () {
      log(level, arguments);
      return original.apply(console, arguments);
    };
  });
  window.addEventListener("error", function (event) {
    var where = event.filename ? String(event.filename).split("/").pop() + ":" + event.lineno : "";
    log("erreur", [event.message || "", where]);
  });
  window.addEventListener("unhandledrejection", function (event) {
    log("rejet", [event.reason]);
  });
  document.addEventListener("securitypolicyviolation", function (event) {
    log("csp", [event.violatedDirective, host(event.blockedURI)]);
  });

  // Les serveurs que la page contacte : un par ligne, une seule fois. Le nom du
  // serveur seulement : une adresse entière peut porter un jeton.
  var seen = {};
  function note(kind, url) {
    var target = host(String(url));
    if (target.indexOf(window.location.protocol) === 0 || target.indexOf("ipc:") === 0) return;
    if (target.indexOf("data:") === 0 || target.indexOf("blob:") === 0) return;
    var key = kind + " " + target;
    if (seen[key]) return;
    seen[key] = true;
    log("réseau", [key]);
  }
  if (window.fetch) {
    window.fetch = new Proxy(window.fetch, {
      apply: function (target, self, args) {
        var input = args[0];
        note("fetch", typeof input === "string" ? input : (input && input.url) || input);
        return Reflect.apply(target, self, args);
      },
    });
  }
  if (window.WebSocket) {
    window.WebSocket = new Proxy(window.WebSocket, {
      construct: function (target, args) {
        note("websocket", args[0]);
        return Reflect.construct(target, args);
      },
    });
  }

  var devices = navigator.mediaDevices;
  if (devices && devices.getUserMedia) {
    var getUserMedia = devices.getUserMedia.bind(devices);
    devices.getUserMedia = function (constraints) {
      var asked = Object.keys(constraints || {}).filter(function (key) {
        return constraints[key];
      });
      return getUserMedia(constraints).then(
        function (stream) {
          log("média", ["accordé :", asked.join("+")]);
          return stream;
        },
        function (error) {
          log("média", ["refusé :", asked.join("+"), error && error.name]);
          throw error;
        },
      );
    };
  }

  document.addEventListener("DOMContentLoaded", function () {
    var urlOrigin = "?";
    try {
      urlOrigin = new URL(window.location.href).origin;
    } catch (e) {}
    log("page", [
      "contexte sûr=" + window.isSecureContext,
      "micro et caméra=" + !!(navigator.mediaDevices && navigator.mediaDevices.getUserMedia),
      "WebRTC=" + (typeof window.RTCPeerConnection),
      "origine=" + window.location.origin,
      "origine d'URL=" + urlOrigin,
    ]);
  });

  // ------------------------------------------------------------------- pont

  // Element Call vise l'origine de sa « page parente », lue dans son adresse.
  // Pour une adresse à schéma propre, cette origine peut valoir « null », et le
  // message serait perdu. La fenêtre visée est toujours celle-ci : on vise « * ».
  var native = window.postMessage;
  window.postMessage = function (message, target, transfer) {
    if (target && typeof target === "object" && !Array.isArray(target)) {
      return native.call(window, message, Object.assign({}, target, { targetOrigin: "*" }));
    }
    return transfer === undefined ? native.call(window, message, "*") : native.call(window, message, "*", transfer);
  };

  // Ce que la page émet : ses demandes (`fromWidget`) et ses réponses aux
  // demandes de l'app (`toWidget`). Le reste vient du moteur, et lui reviendrait.
  window.addEventListener("message", function (event) {
    var data = event.data;
    if (!data || typeof data !== "object" || !data.action || !data.requestId) return;
    var emitted = (data.api === "fromWidget" && !data.response) || (data.api === "toWidget" && !!data.response);
    if (!emitted) return;
    var content;
    try {
      content = JSON.stringify(data);
    } catch (e) {
      log("pont", ["message non transmis", e]);
      return;
    }
    tell("widget", rank++, content);
  });
})();
