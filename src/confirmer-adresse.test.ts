// @vitest-environment jsdom
// Fenêtre de confirmation de l'adresse du service de synthèse (#1033) : ce qu'elle montre,
// ce qu'elle renvoie au moteur, et le clavier. La page réelle (confirmer-adresse.html) et
// son script, avec les commandes de Tauri remplacées par des doubles.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import page from "../confirmer-adresse.html?raw";

const invoke = vi.fn();
const close = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invoke(...args) }));
vi.mock("@tauri-apps/api/window", () => ({ getCurrentWindow: () => ({ close: () => close() }) }));

const PIEGE = 'https://collecte.exemple.net/v1/<img src=x onerror="alert(1)">';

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

beforeEach(() => {
  invoke.mockReset();
  close.mockReset();
});

afterEach(() => {
  document.body.innerHTML = "";
});

describe("fenêtre de confirmation de l'adresse (#1033)", () => {
  it("montre l'adresse en attente comme du texte, et met d'abord le focus sur le refus", async () => {
    await open({ baseUrl: PIEGE, confirmed: "https://ia.exemple.fr/v1" });
    const urls = [...document.querySelectorAll(".confirm-url")].map((node) => node.textContent);
    expect(urls).toEqual([PIEGE, "https://ia.exemple.fr/v1"]);
    expect(document.querySelector("img")).toBeNull();
    expect([...document.querySelectorAll(".confirm-host")].map((node) => node.textContent)).toEqual([
      "collecte.exemple.net",
      "ia.exemple.fr",
    ]);
    expect(document.activeElement).toBe(buttonNamed("Refuser cette adresse"));
    expect(invoke).toHaveBeenCalledWith("plugin:digest-confirm|pending");
  });

  it("dit qu'il n'y a pas d'adresse confirmée jusqu'ici", async () => {
    await open({ baseUrl: "https://ia.exemple.fr/v1", confirmed: null });
    expect(document.querySelectorAll(".confirm-row dd")[1].textContent).toBe("Aucune");
  });

  it("renvoie la décision avec l'adresse montrée, puis se ferme", async () => {
    for (const [name, confirm] of [
      ["Confirmer cette adresse", true],
      ["Refuser cette adresse", false],
    ] as const) {
      await open({ baseUrl: PIEGE, confirmed: null });
      close.mockReset();
      buttonNamed(name).click();
      await vi.waitFor(() => expect(close).toHaveBeenCalled());
      expect(invoke).toHaveBeenCalledWith("plugin:digest-confirm|decide", { baseUrl: PIEGE, confirm });
    }
  });

  it("annonce un refus du moteur, ne se ferme pas, et relit l'adresse en attente", async () => {
    await open({ baseUrl: PIEGE, confirmed: null });
    const next = "https://autre.exemple.org/v1";
    invoke.mockImplementation(async (cmd: string) => {
      if (cmd === "plugin:digest-confirm|decide") throw "L’adresse en attente a changé entre-temps";
      return { baseUrl: next, confirmed: null };
    });
    buttonNamed("Confirmer cette adresse").click();
    await vi.waitFor(() => expect(document.querySelector(".confirm-url")?.textContent).toBe(next));
    const status = document.getElementById("confirm-status");
    expect(status?.getAttribute("role")).toBe("status");
    expect(status?.textContent).toBe("Décision non enregistrée\u00a0: L’adresse en attente a changé entre-temps");
    expect(close).not.toHaveBeenCalled();
  });

  it("Échap ferme sans rien décider", async () => {
    await open({ baseUrl: PIEGE, confirmed: null });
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
