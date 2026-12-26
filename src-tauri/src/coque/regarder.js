// Essai (branche jetable, #1442) : les deux noms de WebRTC, dans la page et dans ses cadres. Il
// regarde seulement s'ils existent : aucune connexion ne s'ouvre.
//
// Joué deux fois dans la page chargée : il lit et ajoute les cadres, puis il relit tout et rend
// une liste de [endroit, nom, ce qu'il a vu]. « présent » et « absent » sont les deux seules
// mesures ; « hors d'atteinte » n'en est pas une.
(function () {
  const NOMS = ["RTCPeerConnection", "webkitRTCPeerConnection"];
  const lire = (ou, vue) =>
    NOMS.forEach((nom) => {
      let vu;
      try {
        vu = nom in vue ? "présent" : "absent";
      } catch {
        vu = "hors d'atteinte";
      }
      window.__essai.lignes.push([ou, nom, vu]);
    });
  const relire = (quand) => window.__essai.cadres.forEach(([ou, cadre]) => lire(`${ou}, ${quand}`, cadre.contentWindow));

  if (!window.__essai) {
    const ecrits = ["vide", "srcdoc"].map((quoi) => [`cadre ${quoi} écrit dans la page`, document.getElementById(`essai-${quoi}`)]);
    window.__essai = { lignes: [], cadres: ecrits };
    (window.__essaiDebut || []).forEach(([nom, vu]) => window.__essai.lignes.push(["page, à son premier script", nom, vu]));
    lire("page chargée", window);
    relire("page chargée");
    const ajouter = (ou, dans, quoi) => {
      const cadre = dans.body.appendChild(Object.assign(dans.createElement("iframe"), quoi));
      window.__essai.cadres.push([ou, cadre]);
      lire(`${ou}, aussitôt`, cadre.contentWindow);
      return cadre;
    };
    const vide = ajouter("cadre vide ajouté après", document, {});
    ajouter("cadre dans ce cadre", vide.contentDocument, {});
    ajouter("cadre about:blank ajouté après", document, { src: "about:blank" });
    ajouter("cadre srcdoc ajouté après", document, { srcdoc: "<p>a</p>" });
    return "posé";
  }
  relire("une seconde après");
  lire("page, une seconde après", window);
  const documents = window.__essai.cadres.map(([ou, cadre]) => {
    try {
      return `${ou} : ${cadre.contentDocument.URL}, « ${cadre.contentDocument.body.textContent.trim()} »`;
    } catch {
      return `${ou} : hors d'atteinte`;
    }
  });
  return { lignes: window.__essai.lignes, documents };
})();
