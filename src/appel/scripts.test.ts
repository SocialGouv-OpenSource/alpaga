// Les deux scripts posés dans l'onglet d'appel avant ceux de sa page (#1161), devant une
// fausse fenêtre : `src-tauri/src/appel/captures.js` et `pont.js`. Aucun appel, aucun micro.

import { describe, expect, it } from "vitest";
import captures from "../../src-tauri/src/appel/captures.js?raw";
import pont from "../../src-tauri/src/appel/pont.js?raw";

describe("le partage d'écran", () => {
  const poser = (MediaDevices: unknown) => new Function("window", captures)({ MediaDevices });

  it("n'est plus demandable, le micro et la caméra si", () => {
    class MediaDevices {
      getUserMedia() {}
      getDisplayMedia() {}
    }
    poser(MediaDevices);
    expect("getDisplayMedia" in new MediaDevices()).toBe(false);
    expect("getUserMedia" in new MediaDevices()).toBe(true);
  });

  it("ne revient pas par une fonction héritée", () => {
    class Parent {
      getDisplayMedia() {}
    }
    class MediaDevices extends Parent {}
    poser(MediaDevices);
    expect((new MediaDevices() as { getDisplayMedia?: unknown }).getDisplayMedia).toBeUndefined();
  });

  it("une page sans capture se charge quand même", () => {
    expect(() => poser(undefined)).not.toThrow();
  });
});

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
    const { partis, ecoutes } = page();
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
      ecoutes.message({ data });
    }
    expect(partis.map(({ genre, rang, contenu }) => [genre, rang, JSON.parse(contenu)])).toEqual([
      ["widget", 0, demande],
      ["widget", 1, reponse],
    ]);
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
