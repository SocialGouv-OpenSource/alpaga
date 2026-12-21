// @vitest-environment jsdom
// « Regrouper les non-lus en tête » (#649) : activé par défaut depuis #766, sauf pour qui l'a décoché.

import { afterEach, describe, expect, it, vi } from "vitest";

const KEY = "alpaga.unreadFirst";

/** Le store d'une page neuve, qui relit le réglage enregistré. */
async function freshStore() {
  vi.resetModules();
  return import("./store");
}

afterEach(() => localStorage.removeItem(KEY));

describe("non-lus en tête par défaut (#766)", () => {
  it("rien d'enregistré : activé", async () => {
    localStorage.removeItem(KEY);
    expect((await freshStore()).getState().unreadFirst).toBe(true);
  });

  it("déjà décoché : le choix est gardé", async () => {
    localStorage.setItem(KEY, "false");
    expect((await freshStore()).getState().unreadFirst).toBe(false);
  });

  it("décoché dans les Préférences : il le reste à la relance", async () => {
    const store = await freshStore();
    store.setUnreadFirst(false);
    expect((await freshStore()).getState().unreadFirst).toBe(false);
  });
});
