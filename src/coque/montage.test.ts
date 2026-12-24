// @vitest-environment jsdom
// Dans l'app, la barre d'onglets n'est chargée que si le moteur dit une intégration allumée.

import { beforeEach, describe, expect, it, vi } from "vitest";
import type { CaseReglage } from "./reglage";

const une = (cle: string, actif: boolean): CaseReglage => ({ cle, titre: cle, description: "", actif });

/** Lance `monterOnglets` dans une page neuve de l'app, devant un moteur simulé. */
async function lancer(cases: CaseReglage[] | "refus", mobile = false) {
  let garde = cases;
  const invoke = vi.fn((commande: string, choix?: { cle: string; actif: boolean }) => {
    if (garde === "refus") return Promise.reject(new Error("refusé"));
    if (commande === "coque_regler" && choix) {
      garde = garde.map((c) => (c.cle === choix.cle ? { ...c, actif: choix.actif } : c));
      return Promise.resolve();
    }
    return Promise.resolve(garde);
  });
  // La fabrique n'est appelée qu'au chargement de `./Coque`.
  const charge = vi.fn();
  const monterCoque = vi.fn();
  vi.doMock("@tauri-apps/api/core", () => ({ invoke }));
  vi.doMock("../mobile/platform", () => ({ IS_MOBILE: mobile }));
  vi.doMock("./Coque", () => {
    charge();
    return { monterCoque };
  });
  const { monterOnglets } = await import("./montage");
  const { reglage } = await import("./reglage");
  monterOnglets();
  // Le temps que la réponse du moteur, puis un chargement, arrivent.
  const attendre = () => new Promise((fini) => setTimeout(fini, 50));
  await attendre();
  return { invoke, charge, monterCoque, reglage, attendre };
}

beforeEach(() => {
  vi.resetModules();
  vi.stubGlobal("__TAURI_INTERNALS__", {});
});

describe("montage de la barre d'onglets, dans l'app", () => {
  it.each([
    ["aucune intégration", [] as CaseReglage[]],
    ["une intégration éteinte", [une("notes", false)]],
    ["un refus du moteur", "refus" as const],
  ])("%s : le moteur est interrogé une fois, et le code de la barre n'est pas chargé", async (_, cases) => {
    const { invoke, charge, monterCoque } = await lancer(cases);
    expect(invoke.mock.calls).toEqual([["coque_reglages"]]);
    expect(charge).not.toHaveBeenCalled();
    expect(monterCoque).not.toHaveBeenCalled();
  });

  it("une intégration allumée : la barre est chargée et montée, une seule fois", async () => {
    const { charge, monterCoque, reglage, attendre } = await lancer([une("notes", true), une("studio", false)]);
    expect([charge.mock.calls.length, monterCoque.mock.calls.length]).toEqual([1, 1]);
    // Relues ou changées ensuite, les cases ne la montent pas deux fois.
    await reglage.lire();
    await reglage.regler("studio", true);
    await reglage.regler("notes", false);
    await attendre();
    expect([charge.mock.calls.length, monterCoque.mock.calls.length]).toEqual([1, 1]);
  });

  it("une case cochée après le lancement la monte aussi", async () => {
    const { charge, monterCoque, reglage, attendre } = await lancer([une("notes", false)]);
    expect(charge).not.toHaveBeenCalled();
    await reglage.regler("notes", true);
    await attendre();
    expect([charge.mock.calls.length, monterCoque.mock.calls.length]).toEqual([1, 1]);
  });

  it("au téléphone, le moteur n'est même pas interrogé", async () => {
    const { invoke, charge } = await lancer([une("notes", true)], true);
    expect(invoke).not.toHaveBeenCalled();
    expect(charge).not.toHaveBeenCalled();
  });
});
