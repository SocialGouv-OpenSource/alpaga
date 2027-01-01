// @vitest-environment jsdom
// Mise à jour de l'app de bureau (#10), côté page : quand Alpaga cherche une version, ce qu'il
// dit d'un échec, « Plus tard », et l'installation jusqu'au redémarrage. Le moteur est simulé :
// la recherche et l'installation réelles (`updates.rs`, greffon de Tauri) ne passent pas ici.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AvailableUpdate, Backend, Channel } from "./types";

const ROOM = "!canal:exemple.org";

const engine = vi.hoisted(() => ({
  /** Recherches en attente de réponse du moteur. */
  checks: [] as Array<{ resolve: (found: AvailableUpdate | null) => void; reject: (e: unknown) => void }>,
  /** Installations en attente : le moteur n'y répond que par un échec, sinon l'app redémarre. */
  installs: [] as Array<{ reject: (e: unknown) => void }>,
  /** Premiers messages que le moteur n'a pas fini de ranger (#1655). */
  directs: [] as Array<() => void>,
  /** L'écoute de l'avancement, tant que l'installation dure. */
  progress: null as ((p: { downloaded: number; total: number | null }) => void) | null,
  /** Ce que le moteur a reçu, dans l'ordre. */
  calls: [] as string[],
  /** Ce que le moteur dit de l'installation ; `null` : il ne répond pas. */
  mode: "auto" as "auto" | "manual" | "dev" | null,
}));

vi.mock("./links", async (original) => ({ ...(await original<typeof import("./links")>()), isTauri: () => true }));
vi.mock("./tauri", () => {
  // Le moteur simulé, par le contrat `Backend` (#913) comme par les fonctions gardées pour la démo dans l'app.
  const updates = {
    updateCheck: () =>
      new Promise((resolve, reject) => {
        engine.calls.push("recherche");
        engine.checks.push({ resolve, reject });
      }),
    updateInstall: () =>
      new Promise<void>((_, reject) => {
        engine.calls.push("installation");
        engine.installs.push({ reject });
      }),
    updateMode: async () => engine.mode ?? Promise.reject(new Error("commande inconnue")),
    onUpdateProgress: async (handler: (p: { downloaded: number; total: number | null }) => void) => {
      engine.progress = handler;
      return () => {
        engine.progress = null;
      };
    },
  };
  return {
    createTauriBackend: (): Backend =>
      new Proxy(
        {
          mode: "tauri",
          on: async () => () => {},
          sessionState: async () => ({ kind: "ready", userId: "@moi:exemple.org", displayName: "Moi", avatar: null, verified: true }),
          roomsSnapshot: async () => ({ teams: [], channels: [{ id: ROOM, aliases: [], encrypted: true } as unknown as Channel], sections: [], sectionOrder: [] }),
          threadsParticipated: async () => ({ items: [], loading: false }),
          savedMessages: async () => [],
          draftLoad: async () => null,
          draftSave: async (_room: string, _thread: string | null, draft: { text: string } | null) => void engine.calls.push(`brouillon:${draft?.text ?? ""}`),
          directDraftSave: (_person: unknown, text: string | null) =>
            new Promise<void>((done) => {
              engine.calls.push(`premier message:${text ?? ""}`);
              engine.directs.push(done);
            }),
          ...updates,
        } as Record<string, unknown>,
        { get: (target, name: string) => (name in target ? target[name] : async () => undefined) },
      ) as unknown as Backend,
    startupProbe: async () => false,
    startupProbeDone: async () => {},
    ...updates,
  };
});

const { UPDATE_INTERVAL, checkForUpdate, directKey, dismissUpdate, getState, installUpdate, loadUpdateMode, messagePerson, setDraft, setState, start, startUpdateChecks, updateNow } =
  await import("./store");

const update = () => getState().update;
/** Laisse passer les promesses en cours, sans avancer l'horloge. */
const settle = () => vi.advanceTimersByTimeAsync(0);
/** Le moteur répond à la plus ancienne recherche en attente. */
async function answer(found: AvailableUpdate | null) {
  engine.checks.shift()?.resolve(found);
  await settle();
}
async function refuse(reason: unknown) {
  engine.checks.shift()?.reject(reason);
  await settle();
}

describe("mise à jour de l'app de bureau (#10)", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    engine.checks.length = 0;
    engine.installs.length = 0;
    engine.directs.length = 0;
    engine.calls.length = 0;
    engine.progress = null;
    engine.mode = "auto";
    setState({ update: { kind: "idle" }, updateDismissed: null, updateMode: "auto" });
  });

  afterEach(() => {
    vi.clearAllTimers();
    vi.useRealTimers();
  });

  it("cherche au lancement, puis toutes les 6 heures, sans doubler la minuterie", async () => {
    startUpdateChecks();
    startUpdateChecks();
    expect(engine.calls).toEqual(["recherche"]);
    await answer(null);
    expect(update()).toEqual({ kind: "current" });

    await vi.advanceTimersByTimeAsync(UPDATE_INTERVAL - 1);
    expect(engine.calls).toEqual(["recherche"]);
    await vi.advanceTimersByTimeAsync(1);
    expect(engine.calls).toEqual(["recherche", "recherche"]);
    expect(UPDATE_INTERVAL).toBe(6 * 60 * 60 * 1000);
    await answer({ version: "0.5.0", notes: "Version 0.5.0 d’Alpaga." });
    expect(update()).toEqual({ kind: "available", version: "0.5.0", notes: "Version 0.5.0 d’Alpaga." });
  });

  it("une recherche automatique qui échoue ne dit rien, et garde la version déjà trouvée", async () => {
    void checkForUpdate();
    expect(update()).toEqual({ kind: "idle" });
    await refuse("recherche d'une mise à jour: hors ligne");
    expect(update()).toEqual({ kind: "idle" });

    setState({ update: { kind: "available", version: "0.5.0", notes: null } });
    void checkForUpdate();
    await refuse("hors ligne");
    expect(update()).toEqual({ kind: "available", version: "0.5.0", notes: null });
  });

  it("« Rechercher une mise à jour » : dit qu'il cherche, puis le résultat ou l'échec", async () => {
    void checkForUpdate(true);
    expect(update()).toEqual({ kind: "checking" });
    // Un second clic pendant la recherche n'en lance pas une autre.
    void checkForUpdate(true);
    expect(engine.calls).toEqual(["recherche"]);
    await answer(null);
    expect(update()).toEqual({ kind: "current" });

    void checkForUpdate(true);
    await refuse("recherche d'une mise à jour: hors ligne");
    expect(update()).toEqual({ kind: "failed", message: "recherche d'une mise à jour: hors ligne", version: null });

    // Après un échec de recherche, rien à installer.
    await installUpdate();
    expect(engine.calls).not.toContain("installation");

    void checkForUpdate(true);
    await answer({ version: "0.5.0", notes: null });
    expect(update()).toEqual({ kind: "available", version: "0.5.0", notes: null });
  });

  it("une version pour un macOS plus récent : dite, jamais installée (#1431)", async () => {
    const needs = { minimum: "14", system: "13.6" };
    void checkForUpdate();
    await answer({ version: "0.5.0", notes: "Notes.", needs });
    expect(update()).toEqual({ kind: "blocked", version: "0.5.0", ...needs });
    await installUpdate();
    // L'écran de secours cherche de nouveau, puis n'installe rien.
    void updateNow();
    await answer({ version: "0.5.0", notes: null, needs });
    expect(update()).toMatchObject({ kind: "blocked" });
    expect(engine.calls).toEqual(["recherche", "recherche"]);

    // macOS mis à jour : la recherche suivante la propose.
    void checkForUpdate(true);
    await answer({ version: "0.5.0", notes: null, needs: null });
    expect(update()).toEqual({ kind: "available", version: "0.5.0", notes: null });
  });

  it("« Plus tard » ferme l'avis de cette version, pas celui de la suivante", () => {
    dismissUpdate();
    expect(getState().updateDismissed).toBeNull();

    setState({ update: { kind: "available", version: "0.5.0", notes: null } });
    dismissUpdate();
    expect(getState().updateDismissed).toBe("0.5.0");
    // La version reste proposée dans « À propos ».
    expect(update()).toEqual({ kind: "available", version: "0.5.0", notes: null });

    setState({ update: { kind: "available", version: "0.5.1", notes: null } });
    expect(getState().updateDismissed).not.toBe("0.5.1");
  });

  it("installe : avancement en pour cent, sans dépasser 100, inconnu sans taille", async () => {
    setState({ update: { kind: "available", version: "0.5.0", notes: null } });
    void installUpdate();
    expect(update()).toEqual({ kind: "installing", version: "0.5.0", percent: null });
    await settle();
    expect(engine.calls).toEqual(["installation"]);

    engine.progress?.({ downloaded: 512, total: 2048 });
    expect(update()).toEqual({ kind: "installing", version: "0.5.0", percent: 25 });
    engine.progress?.({ downloaded: 4096, total: 2048 });
    expect(update()).toEqual({ kind: "installing", version: "0.5.0", percent: 100 });
    engine.progress?.({ downloaded: 4096, total: null });
    expect(update()).toEqual({ kind: "installing", version: "0.5.0", percent: null });

    // Pendant l'installation, ni autre recherche ni autre installation.
    void checkForUpdate(true);
    void installUpdate();
    await settle();
    expect(engine.calls).toEqual(["installation"]);
    expect(update().kind).toBe("installing");
  });

  it("une installation qui échoue se dit, garde la version et se réessaie", async () => {
    setState({ update: { kind: "available", version: "0.5.0", notes: null } });
    void installUpdate();
    await settle();
    engine.installs.shift()?.reject("installation de la mise à jour: signature invalide");
    await settle();
    expect(update()).toEqual({ kind: "failed", message: "installation de la mise à jour: signature invalide", version: "0.5.0" });
    // L'avancement n'est plus écouté.
    expect(engine.progress).toBeNull();

    void installUpdate();
    expect(update()).toEqual({ kind: "installing", version: "0.5.0", percent: null });
    await settle();
    expect(engine.calls).toEqual(["installation", "installation"]);

    // « Plus tard » après un échec : l'avis de cette version se ferme aussi.
    engine.installs.shift()?.reject(new Error("réseau coupé"));
    await settle();
    expect(update()).toEqual({ kind: "failed", message: "réseau coupé", version: "0.5.0" });
    dismissUpdate();
    expect(getState().updateDismissed).toBe("0.5.0");
  });

  it("le paquet .deb et une compilation de développement se savent sans mise à jour (#918)", async () => {
    expect(getState().updateMode).toBe("auto");
    engine.mode = "manual";
    await loadUpdateMode();
    expect(getState().updateMode).toBe("manual");
    engine.mode = "dev";
    await loadUpdateMode();
    expect(getState().updateMode).toBe("dev");

    // Un moteur qui ne répond pas ne change rien : le bouton de recherche reste.
    engine.mode = null;
    await loadUpdateMode();
    expect(getState().updateMode).toBe("dev");
  });

  it("une recherche qui répond pendant l'installation ne la remplace pas", async () => {
    setState({ update: { kind: "available", version: "0.5.0", notes: null } });
    void checkForUpdate();
    void installUpdate();
    await answer(null);
    expect(update()).toEqual({ kind: "installing", version: "0.5.0", percent: null });
  });

  it("écran de secours : un clic cherche, puis installe la version trouvée", async () => {
    void updateNow();
    expect(update()).toEqual({ kind: "checking" });
    await answer({ version: "0.5.0", notes: null });
    expect(engine.calls).toEqual(["recherche", "installation"]);

    // Un échec se réessaie sans nouvelle recherche.
    engine.installs.shift()?.reject("téléchargement interrompu");
    await settle();
    expect(update()).toMatchObject({ kind: "failed", version: "0.5.0" });
    void updateNow();
    await settle();
    expect(engine.calls).toEqual(["recherche", "installation", "installation"]);
  });

  it("écran de secours : l'échec d'une seconde recherche n'efface ni la version trouvée, ni l'installation", async () => {
    // Celle du lancement et celle de l'écran partent ensemble.
    void checkForUpdate();
    void checkForUpdate(true);
    void checkForUpdate();
    expect(engine.calls).toEqual(["recherche", "recherche"]);
    await answer({ version: "0.5.0", notes: null });
    expect(update()).toMatchObject({ kind: "available", version: "0.5.0" });
    void installUpdate();
    await settle();
    await refuse("hors ligne");
    expect(update()).toMatchObject({ kind: "installing", version: "0.5.0" });
  });

  it("écran de secours : rien de plus récent, ou pas de réseau, n'installe rien", async () => {
    void updateNow();
    await answer(null);
    expect(update()).toEqual({ kind: "current" });
    void updateNow();
    await refuse("hors ligne");
    expect(update()).toMatchObject({ kind: "failed", version: null });
    expect(engine.calls).toEqual(["recherche", "recherche"]);
  });

  it("range le brouillon en cours avant d'installer, pour le retrouver au redémarrage", async () => {
    await start();
    await settle();
    engine.calls.length = 0;
    setDraft(ROOM, "Réponse commencée");
    // Rien n'est encore rangé : l'écriture attend la fin de la frappe.
    expect(engine.calls).toEqual([]);

    setState({ update: { kind: "available", version: "0.5.0", notes: null } });
    void installUpdate();
    await settle();
    expect(engine.calls).toEqual(["brouillon:Réponse commencée", "installation"]);
  });

  it("un premier message long à ranger ne retient pas les brouillons des canaux ; l'installation l'attend (#1655)", async () => {
    await start();
    await settle();
    engine.calls.length = 0;
    const lea = { userId: "@lea:exemple.fr", name: "Léa Exemple", avatar: null, email: null, external: false };
    await messagePerson(lea);
    setDraft(directKey(lea.userId), "Bonjour");
    await vi.advanceTimersByTimeAsync(600);
    setDraft(ROOM, "Dans le canal");
    await vi.advanceTimersByTimeAsync(600);
    expect(engine.calls).toEqual(["premier message:Bonjour", "brouillon:Dans le canal"]);

    setState({ update: { kind: "available", version: "0.5.0", notes: null } });
    void installUpdate();
    await settle();
    expect(engine.calls).not.toContain("installation");
    engine.directs.forEach((done) => done());
    await settle();
    expect(engine.calls[engine.calls.length - 1]).toBe("installation");
  });
});
