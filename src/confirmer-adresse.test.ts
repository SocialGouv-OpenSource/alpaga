// @vitest-environment jsdom
// Fenêtre de confirmation de l'adresse du service de synthèse (#1033) : ce qu'elle montre,
// ce qu'elle renvoie au moteur, et le clavier. La page réelle (confirmer-adresse.html) et
// son script, avec les commandes de Tauri remplacées par des doubles. La mise en page
// (débordement, défilement) s'essaie dans de vrais navigateurs : e2e/bureau/confirmer-adresse.spec.ts.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import page from "../confirmer-adresse.html?raw";

const invoke = vi.fn();
const close = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invoke(...args) }));
vi.mock("@tauri-apps/api/window", () => ({ getCurrentWindow: () => ({ close: () => close() }) }));

// jsdom n'a pas matchMedia : le script y suit les changements de zoom.
window.matchMedia = ((query: string) =>
  ({ media: query, matches: false, addEventListener: () => undefined }) as unknown as MediaQueryList) as typeof window.matchMedia;

const PIEGE = 'https://collecte.exemple.net/v1/<img src=x onerror="alert(1)">';
const TOKEN = "0123456789abcdef0123456789abcdef";

/** La page telle que la fenêtre la charge, puis son script. */
async function open(pending: unknown) {
  invoke.mockImplementation(async (cmd: string) => {
    if (cmd === "plugin:digest-confirm|pending") return pending;
    return null;
  });
  document.body.innerHTML = new DOMParser().parseFromString(page, "text/html").body.innerHTML;
  vi.resetModules();
  await import("./confirmer-adresse");
  await vi.waitFor(() => expect(document.getElementById("confirm-body")?.getAttribute("aria-busy")).toBe("false"));
}

const buttonNamed = (name: string) =>
  [...document.querySelectorAll("button")].find((button) => button.textContent === name) as HTMLButtonElement;
const keyField = () => document.getElementById("confirm-key") as HTMLInputElement;

/** Attend la fin du temps de lecture : les boutons de décision répondent. */
async function armed() {
  await vi.waitFor(
    () => expect(document.querySelectorAll('button[data-decision][aria-disabled="true"]').length).toBe(0),
    { timeout: 3000 },
  );
}

beforeEach(() => {
  invoke.mockReset();
  close.mockReset();
});

afterEach(() => {
  document.body.innerHTML = "";
});

describe("fenêtre de confirmation de l'adresse (#1033)", () => {
  it("montre l'adresse comme du texte, le serveur en avant, et met le focus sur le titre", async () => {
    await open({ baseUrl: PIEGE, confirmed: "https://ia.exemple.fr/v1", token: TOKEN });
    expect(document.querySelector(".confirm-url")?.textContent).toBe(PIEGE);
    expect(document.querySelector("img")).toBeNull();
    expect([...document.querySelectorAll(".confirm-host")].map((node) => node.textContent)).toEqual([
      "collecte.exemple.net",
    ]);
    // L'adresse confirmée jusqu'ici, en retrait, jamais en gras.
    expect(document.querySelector(".confirm-previous")?.textContent).toBe(
      "Adresse confirmée jusqu’ici\u00a0: https://ia.exemple.fr/v1",
    );
    expect(document.querySelector(".confirm-previous strong")).toBeNull();
    // Le serveur à confirmer est dans le nom du bouton.
    expect(buttonNamed("Confirmer collecte.exemple.net")).toBeTruthy();
    expect(document.activeElement).toBe(document.getElementById("confirm-title"));
    expect(keyField().type).toBe("password");
    expect(invoke).toHaveBeenCalledWith("plugin:digest-confirm|pending");
  });

  it("dit ce qui change quand le serveur est le même", async () => {
    await open({
      baseUrl: "https://passerelle.exemple.net/compte-b/v1",
      confirmed: "https://passerelle.exemple.net/compte-a/v1",
      token: TOKEN,
    });
    expect(document.querySelector(".confirm-change")?.textContent).toBe(
      "Même serveur que l’adresse confirmée, autre chemin\u00a0: /compte-b/v1 au lieu de /compte-a/v1. Sur un service partagé, le chemin peut désigner le compte d’une autre personne.",
    );
  });

  it("pour une nouvelle clé de l'adresse confirmée, dit que seule la clé change", async () => {
    await open({ baseUrl: "https://ia.exemple.fr/v1", confirmed: "https://ia.exemple.fr/v1", token: TOKEN });
    expect(document.querySelector(".confirm-change")?.textContent).toBe(
      "Adresse déjà confirmée\u00a0: seule la clé change.",
    );
    expect(document.querySelector(".confirm-previous")).toBeNull();
    expect(buttonNamed("Garder la clé actuelle")).toBeTruthy();
    expect(buttonNamed("Enregistrer la clé pour ia.exemple.fr")).toBeTruthy();
  });

  it("sans adresse confirmée, ne montre ni ancienne adresse ni changement", async () => {
    await open({ baseUrl: "https://ia.exemple.fr/v1", confirmed: null, token: TOKEN });
    expect(document.querySelector(".confirm-previous")).toBeNull();
    expect(document.querySelector(".confirm-change")).toBeNull();
  });

  it("ne décide rien pendant le temps de lecture", async () => {
    await open({ baseUrl: PIEGE, confirmed: null, token: TOKEN });
    keyField().value = "cle-saisie";
    buttonNamed("Confirmer collecte.exemple.net").click();
    buttonNamed("Refuser cette adresse").click();
    expect(invoke).not.toHaveBeenCalledWith("plugin:digest-confirm|decide", expect.anything());
    expect(document.getElementById("confirm-status")?.textContent).toContain("Lisez l’adresse avant de décider");
    // Revenue au premier plan, la fenêtre réarme le temps de lecture.
    await armed();
    window.dispatchEvent(new Event("focus"));
    buttonNamed("Confirmer collecte.exemple.net").click();
    expect(invoke).not.toHaveBeenCalledWith("plugin:digest-confirm|decide", expect.anything());
  });

  it("renvoie le jeton montré et la clé saisie, puis se ferme", async () => {
    await open({ baseUrl: PIEGE, confirmed: null, token: TOKEN });
    await armed();
    keyField().value = " cle-saisie ";
    buttonNamed("Confirmer collecte.exemple.net").click();
    await vi.waitFor(() => expect(close).toHaveBeenCalled());
    expect(invoke).toHaveBeenCalledWith("plugin:digest-confirm|decide", {
      token: TOKEN,
      confirm: true,
      key: " cle-saisie ",
    });
  });

  it("pendant que le moteur interroge le service, dit d'attendre et ne prend pas une seconde décision (#1670)", async () => {
    await open({ baseUrl: PIEGE, confirmed: null, token: TOKEN });
    await armed();
    let answer = () => {};
    invoke.mockImplementation((cmd: string) =>
      cmd === "plugin:digest-confirm|decide" ? new Promise((resolve) => (answer = () => resolve(null))) : Promise.resolve(null),
    );
    keyField().value = "cle-saisie";
    buttonNamed("Confirmer collecte.exemple.net").click();
    expect(document.getElementById("confirm-status")?.textContent).toBe(
      "Enregistrement en cours\u00a0: il peut prendre quelques secondes. Fermer la fenêtre ne l’arrête pas.",
    );
    // « Échap ferme la fenêtre sans décider » n'est plus vrai.
    expect(document.body.textContent).not.toContain("sans décider");
    buttonNamed("Confirmer collecte.exemple.net").click();
    buttonNamed("Refuser cette adresse").click();
    expect(invoke.mock.calls.filter(([cmd]) => cmd === "plugin:digest-confirm|decide")).toHaveLength(1);
    expect(close).not.toHaveBeenCalled();
    answer();
    await vi.waitFor(() => expect(close).toHaveBeenCalled());
  });

  it("refuse sans envoyer la clé, puis se ferme", async () => {
    await open({ baseUrl: PIEGE, confirmed: null, token: TOKEN });
    await armed();
    keyField().value = "cle-saisie";
    buttonNamed("Refuser cette adresse").click();
    await vi.waitFor(() => expect(close).toHaveBeenCalled());
    expect(invoke).toHaveBeenCalledWith("plugin:digest-confirm|decide", { token: TOKEN, confirm: false, key: null });
  });

  it("sans clé saisie, ne confirme pas et le dit", async () => {
    await open({ baseUrl: PIEGE, confirmed: null, token: TOKEN });
    await armed();
    keyField().value = "  ";
    buttonNamed("Confirmer collecte.exemple.net").click();
    expect(document.getElementById("confirm-status")?.textContent).toBe("Saisissez la clé du service.");
    expect(invoke).not.toHaveBeenCalledWith("plugin:digest-confirm|decide", expect.anything());
    expect(close).not.toHaveBeenCalled();
  });

  it("annonce un refus du moteur, ne se ferme pas, et relit ce qui attend", async () => {
    await open({ baseUrl: PIEGE, confirmed: null, token: TOKEN });
    await armed();
    const next = "https://autre.exemple.org/v1";
    invoke.mockImplementation(async (cmd: string) => {
      if (cmd === "plugin:digest-confirm|decide") throw "L’adresse en attente a changé entre-temps";
      return { baseUrl: next, confirmed: null, token: "autre" };
    });
    keyField().value = "cle-saisie";
    buttonNamed("Confirmer collecte.exemple.net").click();
    await vi.waitFor(() => expect(document.querySelector(".confirm-url")?.textContent).toBe(next));
    const status = document.getElementById("confirm-status");
    expect(status?.getAttribute("role")).toBe("status");
    expect(status?.textContent).toBe("Décision non enregistrée\u00a0: L’adresse en attente a changé entre-temps");
    expect(close).not.toHaveBeenCalled();
    // Le nouvel enregistrement est armé de nouveau.
    expect(buttonNamed("Confirmer autre.exemple.org").getAttribute("aria-disabled")).toBe("true");
  });

  it("Entrée dans le champ et Échap ne décident rien ; Échap ferme", async () => {
    await open({ baseUrl: PIEGE, confirmed: null, token: TOKEN });
    expect(document.body.textContent).toContain("Échap ferme la fenêtre sans décider");
    await armed();
    keyField().value = "cle-saisie";
    keyField().dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
    await vi.waitFor(() => expect(close).toHaveBeenCalled());
    expect(invoke).not.toHaveBeenCalledWith("plugin:digest-confirm|decide", expect.anything());
  });

  it("sans adresse en attente, le dit et propose de fermer", async () => {
    await open(null);
    expect(document.getElementById("confirm-body")?.textContent).toContain("Aucune adresse n’attend de confirmation.");
    expect(document.activeElement).toBe(buttonNamed("Fermer"));
  });
});
