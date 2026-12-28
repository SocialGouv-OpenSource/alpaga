// Le script posé dans l'onglet d'appel avant ceux de sa page (#1161), devant une fausse
// fenêtre : `src-tauri/src/appel/pont.js`. Aucun appel, aucun micro.

import { describe, expect, it } from "vitest";
import pont from "../../src-tauri/src/appel/pont.js?raw";

type Ecoute = (evenement: unknown) => void;

/** La page d'un appel : ce qui part au moteur, ce que la fenêtre reçoit. */
function page() {
  const partis: { genre: string; rang: number; contenu: string }[] = [];
  const postes: unknown[][] = [];
  const ecoutes: Record<string, Ecoute> = {};
  const fenetre = {
    ipc: { postMessage: (texte: string) => partis.push(JSON.parse(texte)) },
    postMessage: (...recu: unknown[]) => void postes.push(recu),
    addEventListener: (nom: string, ecoute: Ecoute) => void (ecoutes[nom] = ecoute),
  };
  const document = { addEventListener: (nom: string, ecoute: Ecoute) => void (ecoutes[nom] = ecoute) };
  new Function("window", "document", pont)(fenetre, document);
  return { partis, postes, fenetre, ecoutes };
}

describe("le pont vers le moteur", () => {
  it("passe les demandes et les réponses de la page, numérotées, et rien de ce qui vient du moteur", () => {
    const { partis, ecoutes, fenetre } = page();
    const demande = { api: "fromWidget", action: "send_event", requestId: "1" };
    const reponse = { api: "toWidget", action: "capabilities", requestId: "2", response: {} };
    for (const data of [
      demande,
      { ...demande, response: {} },
      { api: "toWidget", action: "capabilities", requestId: "3" },
      { action: "send_event" },
      "texte",
      null,
      reponse,
    ]) {
      ecoutes.message({ data, source: fenetre });
    }
    expect(partis.map(({ genre, rang, contenu }) => [genre, rang, JSON.parse(contenu)])).toEqual([
      ["widget", 0, demande],
      ["widget", 1, { ...reponse, data: {} }],
    ]);
  });

  it("ne recopie pas la demande du moteur dans la réponse : elle peut porter tout l'état du salon", () => {
    const { partis, ecoutes, fenetre } = page();
    const etat = { state: Array.from({ length: 5000 }, (_, i) => ({ state_key: `cle-${i}` })) };
    const demande = { api: "toWidget", widgetId: "w", action: "update_state", requestId: "1", data: etat };
    ecoutes.message({ data: { ...demande, response: {} }, source: fenetre });
    expect(JSON.parse(partis[0].contenu)).toEqual({ ...demande, data: {}, response: {} });
  });

  it("n'écoute que sa propre fenêtre : un cadre posé dans la page ne parle pas au moteur", () => {
    const { partis, ecoutes } = page();
    const data = { api: "fromWidget", action: "send_event", requestId: "1" };
    for (const source of [{}, null, undefined]) {
      ecoutes.message({ data, source });
    }
    expect(partis).toEqual([]);
  });

  it("dit un serveur refusé une seule fois, sans son adresse entière", () => {
    const { partis, ecoutes } = page();
    const refus = (blockedURI: string) =>
      ecoutes.securitypolicyviolation({ blockedURI, effectiveDirective: "connect-src" });
    refus("wss://ailleurs.exemple.fr/rtc?access_token=secret");
    refus("wss://ailleurs.exemple.fr/rtc?access_token=autre");
    refus("ipc");
    expect(partis).toEqual([{ genre: "refus", rang: 0, contenu: "connect-src wss://ailleurs.exemple.fr" }]);
  });

  it("adresse toujours les messages de la page à sa propre fenêtre", () => {
    const { postes, fenetre } = page();
    fenetre.postMessage("a", "null");
    fenetre.postMessage("b", { targetOrigin: "null" });
    expect(postes).toEqual([
      ["a", "*"],
      ["b", { targetOrigin: "*" }],
    ]);
  });
});
