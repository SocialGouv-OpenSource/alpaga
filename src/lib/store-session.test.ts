// Ce que le store garde sur le disque d'une session à l'autre (#101), sans
// navigateur : stockage local en mémoire, et la démo pour moteur. À part de
// store.test.ts : le stockage local doit être là dès l'import du store, et
// pour tout le fichier.

import { beforeEach, describe, expect, it, vi } from "vitest";
import { getState, NO_FILTERS, onSession, openSearch, setDraft, setState, toggleSection } from "./store";

/** Sections repliées d'un compte, déjà sur le disque au chargement du store. */
const COLLAPSED = JSON.stringify({ channels: true });

const stored = vi.hoisted(() => {
  const map = new Map<string, string>([["alpaga.collapsed", JSON.stringify({ channels: true })]]);
  vi.stubGlobal("localStorage", {
    getItem: (key: string) => map.get(key) ?? null,
    setItem: (key: string, value: string) => void map.set(key, value),
    removeItem: (key: string) => void map.delete(key),
  });
  // Minuteries de la démo.
  vi.stubGlobal("window", globalThis);
  return map;
});

/** Liste des messages enregistrés d'avant #101, en clair dans la WebView. */
const LEGACY = JSON.stringify([
  {
    key: "$ev1",
    roomId: "!salon:example.org",
    threadRoot: null,
    sender: "@alice:example.org",
    senderName: "Alice",
    body: "Texte du message",
    ts: 1,
  },
]);

it("au chargement, la démo ne lit pas les sections repliées du compte", () => {
  expect(getState().mode).toBe("demo");
  expect(getState().collapsed).toEqual({});
  expect(stored.get("alpaga.collapsed")).toBe(COLLAPSED);
});

describe("ancienne liste des messages enregistrés", () => {
  beforeEach(() => {
    stored.clear();
    stored.set("alpaga.saved", LEGACY);
  });

  it("reste tant que la session est rangée, même illisible (trousseau refusé)", () => {
    onSession({ kind: "loggedOut", error: "Impossible de lire le trousseau : accès refusé", kept: true });
    expect(stored.get("alpaga.saved")).toBe(LEGACY);
  });

  it("part quand aucune session n'est gardée", () => {
    onSession({ kind: "loggedOut", error: "Votre session a expiré. Reconnectez-vous.", kept: false });
    expect(stored.has("alpaga.saved")).toBe(false);
  });

  it("n'est ni lue ni effacée par la démo", async () => {
    onSession({ kind: "ready", userId: "@vous:demo", displayName: "Vous", avatar: null, verified: true });
    await vi.waitFor(() => expect(getState().session.kind).toBe("ready"));
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(getState().saved).toEqual([]);
    expect(stored.get("alpaga.saved")).toBe(LEGACY);
  });
});

describe("sections repliées du compte", () => {
  beforeEach(() => {
    stored.clear();
    stored.set("alpaga.collapsed", COLLAPSED);
  });

  it("restent tant que la session est rangée, même illisible", () => {
    onSession({ kind: "loggedOut", error: "Impossible de lire le trousseau : accès refusé", kept: true });
    expect(stored.get("alpaga.collapsed")).toBe(COLLAPSED);
  });

  it("partent à la déconnexion", () => {
    onSession({ kind: "loggedOut", error: null, kept: false });
    expect(stored.has("alpaga.collapsed")).toBe(false);
  });

  it("ne sont pas écrites par la démo", () => {
    expect(getState().collapsed).toEqual({});
    toggleSection("dms");
    expect(getState().collapsed).toEqual({ dms: true });
    expect(stored.get("alpaga.collapsed")).toBe(COLLAPSED);
  });
});

describe("mémoire de l'interface", () => {
  it("est vidée à toute fin de session, même si la session reste rangée", () => {
    setDraft("general", "Brouillon du message");
    toggleSection("channels");
    openSearch({ text: "budget", sender: "@alice:example.org" });
    onSession({ kind: "loggedOut", error: "Impossible de lire le trousseau : accès refusé", kept: true });
    expect(getState().drafts).toEqual({});
    expect(getState().collapsed).toEqual({});
    expect(getState().search).toEqual(NO_FILTERS);
  });
});

describe("clé de récupération d'une session vérifiée (#551)", () => {
  const ready = (keysMissing: boolean) =>
    onSession({ kind: "ready", userId: "@vous:demo", displayName: "Vous", avatar: null, verified: true, keysMissing });

  it("la fenêtre de la clé reste ouverte quand la sauvegarde des clés manque à l'appareil", () => {
    ready(true);
    setState({ showRecovery: true });
    ready(true);
    expect(getState().showRecovery).toBe(true);
  });

  it("elle se ferme une fois la sauvegarde ouverte", () => {
    ready(true);
    setState({ showRecovery: true });
    ready(false);
    expect(getState().showRecovery).toBe(false);
  });
});

describe("bandeau de reprise (#1613)", () => {
  it.each([
    ["affiché", true],
    ["pas encore affiché", false],
  ])("%s à la déconnexion, il ne passe pas à la session suivante", async (_, shown) => {
    const { onSyncResuming, SYNC_RESUMING_DELAY } = await import("./store");
    const ready = { kind: "ready", userId: "@vous:exemple.fr", displayName: "Vous", avatar: null, verified: true } as const;
    vi.useFakeTimers();
    try {
      onSession(ready);
      onSyncResuming("veille");
      if (shown) vi.advanceTimersByTime(SYNC_RESUMING_DELAY);
      expect(getState().syncResuming).toBe(shown ? "veille" : null);
      // Le moteur arrête la tâche qui aurait dit la fin de la reprise : elle ne viendra pas.
      onSession({ kind: "loggedOut", error: null });
      expect(getState().syncResuming).toBeNull();
      onSession({ ...ready, userId: "@autre:exemple.fr" });
      vi.advanceTimersByTime(SYNC_RESUMING_DELAY * 2);
      expect(getState().syncResuming).toBeNull();
    } finally {
      onSyncResuming(null);
      vi.useRealTimers();
    }
  });
});

describe("synchronisation en panne (#563)", () => {
  it("le bandeau vient après une panne qui dure, et part au retour", async () => {
    const { onSyncStatus, SYNC_DOWN_DELAY } = await import("./store");
    vi.useFakeTimers();
    try {
      onSyncStatus(false);
      vi.advanceTimersByTime(SYNC_DOWN_DELAY - 1);
      expect(getState().syncDown).toBe(false);
      vi.advanceTimersByTime(1);
      expect(getState().syncDown).toBe("serveur");
      onSyncStatus(true);
      expect(getState().syncDown).toBe(false);
    } finally {
      vi.useRealTimers();
    }
  });

  it("une coupure courte ne fait pas de bandeau", async () => {
    const { onSyncStatus, SYNC_DOWN_DELAY } = await import("./store");
    vi.useFakeTimers();
    try {
      onSyncStatus(false);
      vi.advanceTimersByTime(SYNC_DOWN_DELAY / 2);
      onSyncStatus(true);
      vi.advanceTimersByTime(SYNC_DOWN_DELAY);
      expect(getState().syncDown).toBe(false);
    } finally {
      vi.useRealTimers();
    }
  });

  // Le serveur refuse la synchronisation à chaque reprise (#1544) : le moteur redit la panne.
  it("une panne redite ne repousse pas le bandeau", async () => {
    const { onSyncStatus, SYNC_DOWN_DELAY } = await import("./store");
    vi.useFakeTimers();
    try {
      onSyncStatus(false);
      vi.advanceTimersByTime(SYNC_DOWN_DELAY - 1);
      onSyncStatus(false);
      vi.advanceTimersByTime(1);
      expect(getState().syncDown).toBe("serveur");
    } finally {
      onSyncStatus(true);
      vi.useRealTimers();
    }
  });

  it("sans réseau, l'appareil est en cause ; le réseau revenu, le serveur ne l'est qu'après un délai", async () => {
    const { onNetworkChange, onSyncStatus, SYNC_DOWN_DELAY } = await import("./store");
    vi.useFakeTimers();
    const reseau = (onLine: boolean) => {
      vi.stubGlobal("navigator", { onLine });
      onNetworkChange();
    };
    try {
      reseau(false);
      expect(getState().syncDown).toBe(false);
      onSyncStatus(false);
      vi.advanceTimersByTime(SYNC_DOWN_DELAY);
      expect(getState().syncDown).toBe("reseau");
      reseau(true);
      vi.advanceTimersByTime(SYNC_DOWN_DELAY - 1);
      expect(getState().syncDown).toBe("reseau");
      vi.advanceTimersByTime(1);
      expect(getState().syncDown).toBe("serveur");
      reseau(false);
      expect(getState().syncDown).toBe("reseau");
    } finally {
      onSyncStatus(true);
      vi.unstubAllGlobals();
      vi.useRealTimers();
    }
  });
});
