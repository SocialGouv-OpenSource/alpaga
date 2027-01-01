// @vitest-environment jsdom
// Rapports d'erreur (#1695) : quand l'agent est informé, selon l'état par défaut de la version, et
// ce que montre l'écran quand le moteur refuse un choix. Le reste : `e2e/commun/rapports.spec.ts`.
import { beforeEach, expect, it, vi } from "vitest";
import type { ErrorReports, SessionState } from "./types";

const moteur = vi.hoisted(() => ({ lire: vi.fn(), choisir: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({
  convertFileSrc: (path: string) => path,
  invoke: async (commande: string) => {
    if (commande === "error_reports") return moteur.lire();
    if (commande === "set_error_reports") return moteur.choisir();
    return null;
  },
}));
vi.mock("./links", async (original) => ({ ...(await original<typeof import("./links")>()), isTauri: () => true }));

const { errorReportsToTell, getState, loadErrorReports, sendErrorReports, setState, tellErrorReports } = await import("./store");

const etat = (r: Partial<ErrorReports>): ErrorReports => ({ available: true, choice: null, on: false, last: null, ...r });
const lire = async (r: Partial<ErrorReports>) => {
  moteur.lire.mockResolvedValue(etat(r));
  await loadErrorReports();
};
const aDire = () => errorReportsToTell(getState());

beforeEach(() => {
  localStorage.clear();
  setState({ session: { kind: "ready" } as SessionState, errorReports: null, errorReportsTold: null });
});

it("informe une fois, et de nouveau si l'état par défaut change", async () => {
  expect(aDire()).toBe(false);
  await lire({});
  expect(aDire()).toBe(true);
  tellErrorReports();
  expect(aDire()).toBe(false);
  // Une version suivante envoie sauf refus : ce qui a été dit n'est plus vrai.
  await lire({ on: true });
  expect(aDire()).toBe(true);
});

it("ne dit rien sans adresse de serveur, avant la connexion, ni à qui a déjà choisi", async () => {
  await lire({ available: false });
  tellErrorReports();
  expect(aDire()).toBe(false);
  expect(getState().errorReportsTold).toBeNull();
  await lire({ choice: false });
  expect(aDire()).toBe(false);
  await lire({});
  setState({ session: { kind: "loading" } });
  expect(aDire()).toBe(false);
});

it("un choix refusé par le moteur : l'erreur remonte, l'écran montre ce qui s'applique", async () => {
  await lire({ choice: true, on: true });
  moteur.choisir.mockRejectedValue(new Error("disque plein"));
  // Le moteur a cessé d'envoyer, même si le choix ne s'est pas écrit.
  moteur.lire.mockResolvedValue(etat({ choice: true, on: false }));
  await expect(sendErrorReports(false)).rejects.toThrow("disque plein");
  expect(getState().errorReports).toMatchObject({ on: false });
});
