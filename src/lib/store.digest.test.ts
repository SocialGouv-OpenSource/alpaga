// Synthèse (#1022), côté magasin : l'état reçu du moteur, la vue, le repère de lecture qui ne
// part que pour la vue ouverte, l'échec d'« Actualiser » gardé à l'écran, et la mémoire vidée à
// la déconnexion. Un faux moteur répond quand l'essai le décide.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { NO_DIGEST, unreadDigests } from "./digest";
import type { Backend, BackendEvents, DigestEntry, DigestState } from "./types";

const engine = vi.hoisted(() => ({
  /** Ce que le store a branché sur le faux moteur. */
  events: null as BackendEvents | null,
  /** Le compte de la session que le faux moteur ouvre. */
  userId: "@moi:exemple.org",
  /** Ce que `digestState` rend à l'ouverture de la session. */
  initial: undefined as unknown,
  /** `digestState` retenue : l'essai y répond quand il le décide. */
  holdState: false,
  states: [] as Array<{ resolve: (state: unknown) => void; reject: (e: unknown) => void }>,
  /** La fenêtre est-elle au premier plan ? */
  focused: true,
  /** Repères de lecture reçus, dans l'ordre, et leurs réponses en attente. */
  seen: [] as number[],
  seenReplies: [] as Array<{ resolve: (state: unknown) => void; reject: (e: unknown) => void }>,
  /** « Actualiser » en attente de réponse. */
  runs: [] as Array<{ resolve: (state: unknown) => void; reject: (e: unknown) => void }>,
}));

vi.mock("./demo", () => ({
  createDemoBackend: (): Backend =>
    new Proxy(
      {
        mode: "demo",
        on: async (next: BackendEvents) => {
          engine.events = next;
          return () => {};
        },
        sessionState: async () => ({ kind: "ready", userId: engine.userId, displayName: "Moi", avatar: null, verified: true }),
        roomsSnapshot: async () => ({ teams: [], channels: [], sections: [], sectionOrder: [] }),
        threadsParticipated: async () => ({ items: [], loading: false }),
        savedMessages: async () => [],
        digestState: () =>
          engine.holdState
            ? new Promise((resolve, reject) => engine.states.push({ resolve, reject }))
            : Promise.resolve(engine.initial),
        digestSeen: (ts: number) =>
          new Promise((resolve, reject) => {
            engine.seen.push(ts);
            engine.seenReplies.push({ resolve, reject });
          }),
        digestRunNow: () => new Promise((resolve, reject) => engine.runs.push({ resolve, reject })),
      } as Record<string, unknown>,
      { get: (target, name: string) => (name in target ? target[name] : async () => undefined) },
    ) as unknown as Backend,
}));

const { enterDemo, getState, mainLabel, markCurrentRead, runDigest, showDigest } = await import("./store");

const entry = (id: string, ts: number): DigestEntry => ({
  id,
  ts,
  title: `Synthèse ${id}`,
  items: [],
  from: ts - 1000,
  to: ts,
  rooms: 2,
  messages: 5,
  truncated: false,
});

/** Un état du moteur, pour le compte de la session en cours sauf si `over` en dit un autre. */
const digest = (over: Partial<DigestState> = {}): DigestState => ({
  ...NO_DIGEST,
  userId: engine.userId,
  available: true,
  enabled: true,
  hasKey: true,
  entries: [entry("a", 100), entry("b", 200)],
  lastRun: { ts: 200, error: null, found: true },
  seen: 100,
  ...over,
});

/** Laisse passer les promesses en cours, sans avancer l'horloge. */
const settle = () => vi.advanceTimersByTimeAsync(0);
const unread = () => unreadDigests(getState().digest);

async function open(initial: unknown = digest()) {
  engine.initial = initial;
  const started = enterDemo();
  await vi.advanceTimersByTimeAsync(2_000);
  await started;
}

describe("Synthèse (#1022)", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    vi.stubGlobal("window", globalThis);
    vi.stubGlobal("document", { hasFocus: () => engine.focused });
    vi.spyOn(console, "warn").mockImplementation(() => {});
    engine.events = null;
    engine.userId = "@moi:exemple.org";
    engine.holdState = false;
    engine.states.length = 0;
    engine.focused = true;
    engine.seen.length = 0;
    engine.seenReplies.length = 0;
    engine.runs.length = 0;
  });

  afterEach(() => {
    vi.clearAllTimers();
    vi.useRealTimers();
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  it("à l'ouverture de la session, l'état vient du moteur ; la vue fermée, aucun repère ne part", async () => {
    await open();
    expect(getState().digest).toEqual(digest());
    expect(unread()).toBe(1);
    expect(engine.seen).toEqual([]);
  });

  it("une réponse illisible du moteur laisse la Synthèse éteinte, et le dit dans la console", async () => {
    await open({ enabled: true });
    expect(getState().digest).toBe(NO_DIGEST);
    expect(console.warn).toHaveBeenCalledWith("synthèse indisponible\u00a0:", "réponse du moteur illisible.");
  });

  it("l'événement « digest » remplace l'état", async () => {
    await open();
    const next = digest({ entries: [entry("a", 100), entry("b", 200), entry("c", 300)], running: true });
    engine.events?.digest(next);
    expect(getState().digest).toBe(next);
    expect(unread()).toBe(2);
  });

  it("ouvrir la vue confie au moteur la date de la synthèse la plus récente ; le non-lu s'éteint à sa réponse", async () => {
    await open();
    showDigest();
    expect(getState().view).toBe("digest");
    expect(mainLabel(getState())).toBe("Synthèse");
    expect(engine.seen).toEqual([200]);
    expect(unread()).toBe(1);

    engine.seenReplies.shift()?.resolve(digest({ seen: 200 }));
    await settle();
    expect(unread()).toBe(0);
    // Tout est lu : rouvrir la vue n'envoie rien.
    showDigest();
    expect(engine.seen).toEqual([200]);
  });

  it("une synthèse qui arrive : lue aussitôt si la vue est ouverte, non lue sinon", async () => {
    await open(digest({ seen: 200 }));
    const arrived = digest({ entries: [entry("a", 100), entry("b", 200), entry("c", 300)], seen: 200 });

    engine.events?.digest(arrived);
    expect(engine.seen).toEqual([]);
    expect(unread()).toBe(1);

    showDigest();
    expect(engine.seen).toEqual([300]);
    engine.seenReplies.shift()?.resolve({ ...arrived, seen: 300 });
    await settle();

    engine.events?.digest({ ...arrived, entries: [...arrived.entries, entry("d", 400)], seen: 300 });
    expect(engine.seen).toEqual([300, 400]);
  });

  it("la réponse au repère, arrivée après une nouvelle synthèse, ne l'efface pas", async () => {
    await open();
    showDigest();
    const arrived = digest({ entries: [entry("a", 100), entry("b", 200), entry("c", 300)] });
    engine.events?.digest(arrived);
    // Le moteur répond au premier repère avec l'état d'avant la troisième synthèse.
    engine.seenReplies.shift()?.resolve(digest({ seen: 200 }));
    await settle();
    expect(getState().digest.entries.map((e) => e.id)).toEqual(["a", "b", "c"]);
    expect(getState().digest.seen).toBe(200);
    expect(engine.seen).toEqual([200, 300]);
  });

  it("tout est déjà lu d'après le moteur : ouvrir la vue n'envoie rien", async () => {
    await open(digest({ seen: 200 }));
    showDigest();
    expect(engine.seen).toEqual([]);
  });

  it("un événement reçu avant la réponse au repère ne le fait pas repartir", async () => {
    await open();
    showDigest();
    // Le moteur annonce une exécution : son état porte encore l'ancien repère.
    engine.events?.digest(digest({ running: true }));
    expect(engine.seen).toEqual([200]);
  });

  it("le repère refusé par le moteur : la synthèse reste non lue, un message le dit, et la vue rouverte le redemande", async () => {
    await open();
    showDigest();
    engine.seenReplies.shift()?.reject("base verrouillée.");
    await settle();
    expect(unread()).toBe(1);
    expect(getState().toast).toBe("Synthèse\u00a0: lecture non enregistrée (base verrouillée.)");
    showDigest();
    expect(engine.seen).toEqual([200, 200]);
  });

  it("le repère refusé : ni le retour du focus ni un événement ne le redemandent, une synthèse plus récente si", async () => {
    await open();
    showDigest();
    engine.seenReplies.shift()?.reject("base verrouillée.");
    await settle();
    for (let i = 0; i < 3; i++) markCurrentRead();
    engine.events?.digest(digest({ running: true }));
    expect(engine.seen).toEqual([200]);
    engine.events?.digest(digest({ entries: [entry("a", 100), entry("b", 200), entry("c", 300)] }));
    expect(engine.seen).toEqual([200, 300]);
  });

  it("une réponse illisible au repère est un refus, dit de la même façon", async () => {
    await open();
    showDigest();
    engine.seenReplies.shift()?.resolve(undefined);
    await settle();
    expect(unread()).toBe(1);
    expect(getState().toast).toBe("Synthèse\u00a0: lecture non enregistrée (réponse du moteur illisible.)");
  });

  it("après une déconnexion, le repère repart pour le compte suivant", async () => {
    await open();
    showDigest();
    engine.events?.session({ kind: "loggedOut", error: null });
    await open();
    showDigest();
    expect(engine.seen).toEqual([200, 200]);
  });

  it("« Actualiser » : occupé jusqu'à la réponse, qui devient l'état", async () => {
    await open();
    const run = runDigest();
    expect(getState().digest.running).toBe(true);
    // Un second clic pendant l'exécution ne relance rien.
    void runDigest();
    expect(engine.runs).toHaveLength(1);

    const done = digest({ entries: [entry("a", 100), entry("b", 200), entry("c", 300)], lastRun: { ts: 300, error: null, found: true } });
    engine.runs.shift()?.resolve(done);
    await run;
    expect(getState().digest).toBe(done);
    expect(getState().digestError).toBeNull();
  });

  it("« Actualiser » échoue : l'erreur reste à l'écran, les synthèses aussi, et le bouton revient", async () => {
    await open();
    const run = runDigest();
    engine.runs.shift()?.reject(new Error("le service ne répond pas."));
    await run;
    expect(getState().digestError).toBe("le service ne répond pas.");
    expect(getState().digest.running).toBe(false);
    expect(getState().digest.entries.map((e) => e.id)).toEqual(["a", "b"]);

    // Un événement sans nouvelle exécution (le repère d'un autre écran) garde l'erreur ;
    engine.events?.digest(digest({ seen: 200 }));
    expect(getState().digestError).toBe("le service ne répond pas.");
    // une exécution plus récente la remplace.
    engine.events?.digest(digest({ seen: 200, lastRun: { ts: 500, error: null, found: false } }));
    expect(getState().digestError).toBeNull();
  });

  it("relancer efface l'erreur précédente dès le clic", async () => {
    await open();
    const failed = runDigest();
    engine.runs.shift()?.reject("refus.");
    await failed;
    expect(getState().digestError).toBe("refus.");
    void runDigest();
    expect(getState().digestError).toBeNull();
    expect(getState().digest.running).toBe(true);
  });

  it("la Synthèse désactivée pendant qu'on la lit : retour au canal", async () => {
    await open();
    showDigest();
    engine.events?.digest(digest({ enabled: false, entries: [] }));
    expect(getState().view).toBe("channel");
  });

  it("à la déconnexion, la Synthèse quitte la mémoire, et une réponse tardive ne l'y remet pas", async () => {
    await open();
    showDigest();
    const run = runDigest();
    engine.events?.session({ kind: "loggedOut", error: null });
    expect(getState().digest).toBe(NO_DIGEST);
    expect(getState().digestError).toBeNull();
    expect(getState().view).toBe("channel");

    engine.runs.shift()?.resolve(digest({ entries: [entry("c", 300)] }));
    engine.seenReplies.shift()?.resolve(digest({ seen: 200 }));
    await run;
    await settle();
    expect(getState().digest).toBe(NO_DIGEST);
  });

  it("un « Actualiser » en échec après la déconnexion ne laisse pas d'erreur", async () => {
    await open();
    const run = runDigest();
    engine.events?.session({ kind: "loggedOut", error: null });
    engine.runs.shift()?.reject("coupé.");
    await run;
    expect(getState().digestError).toBeNull();
    expect(getState().digest).toBe(NO_DIGEST);
  });

  // ------------------------------------------------------------ session quittée

  it("un événement reçu après la déconnexion ne remet pas les synthèses du compte quitté en mémoire", async () => {
    await open();
    engine.events?.session({ kind: "loggedOut", error: null });
    engine.events?.digest(digest());
    expect(getState().digest).toBe(NO_DIGEST);
  });

  it("un événement d'un autre compte que celui de la session est laissé, et ne fait pas laisser la réponse d'ouverture", async () => {
    await open(digest({ entries: [entry("a1", 100), entry("a2", 200)] }));
    engine.events?.session({ kind: "loggedOut", error: null });
    engine.userId = "@autre:exemple.org";
    engine.holdState = true;
    await open();
    // Fin tardive d'une exécution du compte quitté, arrivée après le « prêt » du suivant.
    engine.events?.digest(digest({ userId: "@moi:exemple.org", entries: [entry("a1", 100), entry("a2", 200), entry("a3", 300)] }));
    expect(getState().digest).toBe(NO_DIGEST);
    engine.states.shift()?.resolve(digest({ entries: [entry("b1", 50)], seen: 0 }));
    await settle();
    expect(getState().digest.entries.map((e) => e.id)).toEqual(["b1"]);
    showDigest();
    expect(engine.seen).toEqual([50]);
  });

  it("déconnexion pendant « Actualiser » : l'événement de fin d'exécution est laissé", async () => {
    await open();
    showDigest();
    void runDigest();
    engine.events?.session({ kind: "loggedOut", error: null });
    engine.events?.digest(digest({ entries: [entry("c", 300)], lastRun: { ts: 300, error: null, found: true } }));
    expect(getState().digest).toBe(NO_DIGEST);
    expect(getState().view).toBe("channel");
  });

  it("l'état demandé à l'ouverture, arrivé après la déconnexion, n'entre pas en mémoire", async () => {
    engine.holdState = true;
    await open();
    expect(engine.states).toHaveLength(1);
    engine.events?.session({ kind: "loggedOut", error: null });
    engine.states.shift()?.resolve(digest());
    await settle();
    expect(getState().digest).toBe(NO_DIGEST);
  });

  it("le repère refusé après la déconnexion ne laisse pas de message", async () => {
    await open();
    showDigest();
    // Le magasin est partagé par les essais du fichier : le message d'un essai précédent peut y être encore.
    const before = getState().toast;
    engine.events?.session({ kind: "loggedOut", error: null });
    engine.seenReplies.shift()?.reject("base fermée.");
    await settle();
    expect(getState().toast).toBe(before);
  });

  it("le refus du repère du compte quitté ne touche pas le compte suivant", async () => {
    await open();
    showDigest();
    engine.events?.session({ kind: "loggedOut", error: null });
    await open();
    showDigest();
    expect(engine.seen).toEqual([200, 200]);
    const before = getState().toast;
    // La réponse au repère du premier compte arrive enfin : un refus.
    engine.seenReplies[0].reject("base fermée.");
    await settle();
    expect(getState().toast).toBe(before);
    // Le repère du second compte est toujours en vol : il ne repart pas.
    engine.events?.digest(digest({ running: true }));
    expect(engine.seen).toEqual([200, 200]);
  });

  // ------------------------------------------------------------ état relu

  it("un événement illisible ne change rien, et le dit dans la console", async () => {
    await open();
    const before = getState().digest;
    engine.events?.digest({ enabled: true } as DigestState);
    expect(getState().digest).toBe(before);
    expect(console.warn).toHaveBeenCalledWith("synthèse\u00a0: événement laissé\u00a0:", "réponse du moteur illisible.");
    // Une synthèse sans ses points : l'écran la parcourrait et tomberait.
    engine.events?.digest(digest({ entries: [{ ...entry("z", 900), items: undefined as never }] }));
    expect(getState().digest).toBe(before);
  });

  it("une réponse illisible d'« Actualiser » est un échec, dit à l'écran", async () => {
    await open();
    const run = runDigest();
    engine.runs.shift()?.resolve({ enabled: true });
    await run;
    expect(getState().digestError).toBe("réponse du moteur illisible.");
    expect(getState().digest.entries.map((e) => e.id)).toEqual(["a", "b"]);
    expect(getState().digest.running).toBe(false);
  });

  // ------------------------------------------------------------ fenêtre en arrière-plan

  it("fenêtre en arrière-plan : la synthèse qui arrive reste non lue, jusqu'au retour du focus", async () => {
    await open(digest({ seen: 200 }));
    showDigest();
    engine.focused = false;
    engine.events?.digest(digest({ entries: [entry("a", 100), entry("b", 200), entry("c", 300)], seen: 200 }));
    expect(engine.seen).toEqual([]);
    expect(unread()).toBe(1);

    // La fenêtre revient au premier plan (`focus`, relié à `markCurrentRead` dans App.tsx).
    engine.focused = true;
    markCurrentRead();
    expect(engine.seen).toEqual([300]);
  });

  it("pendant « à récupérer », le retour du focus n'envoie pas le repère ; la session de nouveau prête, si", async () => {
    await open();
    engine.focused = false;
    showDigest();
    expect(engine.seen).toEqual([]);
    // L'écran de récupération remplace la vue : la fenêtre revient au premier plan, rien ne part.
    engine.events?.session({ kind: "needsRecovery", userId: "@moi:exemple.org" });
    engine.focused = true;
    markCurrentRead();
    expect(engine.seen).toEqual([]);
    engine.events?.session({ kind: "ready", userId: "@moi:exemple.org", displayName: "Moi", avatar: null, verified: true });
    await settle();
    expect(engine.seen).toEqual([200]);
  });

  it("le retour du focus n'envoie rien quand la vue n'est pas la Synthèse", async () => {
    await open();
    markCurrentRead();
    expect(engine.seen).toEqual([]);
  });

  // ------------------------------------------------------------ réponses dans le désordre

  it("deux réponses au repère arrivées dans le désordre : le repère ne recule pas", async () => {
    await open();
    showDigest();
    const three = [entry("a", 100), entry("b", 200), entry("c", 300)];
    engine.events?.digest(digest({ entries: three }));
    expect(engine.seen).toEqual([200, 300]);
    const [first, second] = engine.seenReplies;
    second.resolve(digest({ entries: three, seen: 300 }));
    await settle();
    expect(getState().digest.seen).toBe(300);
    first.resolve(digest({ seen: 200 }));
    await settle();
    expect(getState().digest.seen).toBe(300);
    expect(unread()).toBe(0);
  });

  it("deux demandes d'ouverture, un événement laissé entre elles : la réponse la plus ancienne, arrivée en dernier, est laissée", async () => {
    engine.holdState = true;
    await open();
    expect(engine.states).toHaveLength(1);
    // La session passe par « à récupérer » : la synthèse que le moteur annonce entre-temps est laissée.
    engine.events?.session({ kind: "needsRecovery", userId: "@moi:exemple.org" });
    const three = [entry("a", 100), entry("b", 200), entry("c", 300)];
    engine.events?.digest(digest({ entries: three }));
    engine.events?.session({ kind: "ready", userId: "@moi:exemple.org", displayName: "Moi", avatar: null, verified: true });
    await settle();
    expect(engine.states).toHaveLength(2);
    const [first, second] = engine.states.splice(0, 2);
    second.resolve(digest({ entries: three }));
    await settle();
    expect(getState().digest.entries.map((e) => e.id)).toEqual(["a", "b", "c"]);
    // La réponse à la première demande, prise avant la troisième synthèse, arrive après.
    first.resolve(digest());
    await settle();
    expect(getState().digest.entries.map((e) => e.id)).toEqual(["a", "b", "c"]);
  });

  it("deux demandes d'ouverture, leurs réponses dans l'ordre : chacune entre en mémoire", async () => {
    engine.holdState = true;
    await open();
    engine.events?.session({ kind: "needsRecovery", userId: "@moi:exemple.org" });
    engine.events?.session({ kind: "ready", userId: "@moi:exemple.org", displayName: "Moi", avatar: null, verified: true });
    await settle();
    expect(engine.states).toHaveLength(2);
    const [first, second] = engine.states.splice(0, 2);
    first.resolve(digest());
    await settle();
    expect(getState().digest.entries.map((e) => e.id)).toEqual(["a", "b"]);
    second.resolve(digest({ entries: [entry("a", 100), entry("b", 200), entry("c", 300)] }));
    await settle();
    expect(getState().digest.entries.map((e) => e.id)).toEqual(["a", "b", "c"]);
  });

  /** Deux demandes d'ouverture en vol : la session passe par « à récupérer » et revient. */
  async function twoLoads() {
    engine.holdState = true;
    await open();
    engine.events?.session({ kind: "needsRecovery", userId: "@moi:exemple.org" });
    engine.events?.session({ kind: "ready", userId: "@moi:exemple.org", displayName: "Moi", avatar: null, verified: true });
    await settle();
    expect(engine.states).toHaveLength(2);
    return engine.states.splice(0, 2);
  }

  it("deux demandes d'ouverture : l'échec de la plus ancienne, arrivé après la réponse de la plus récente, ne dit pas la Synthèse illisible", async () => {
    const [first, second] = await twoLoads();
    const three = digest({ entries: [entry("a", 100), entry("b", 200), entry("c", 300)] });
    second.resolve(three);
    await settle();
    first.reject(new Error("panne de lecture."));
    await settle();
    expect(getState().digestUnreadable).toBeNull();
    expect(getState().digest).toBe(three);
  });

  it("deux demandes d'ouverture : la réponse de la plus ancienne, arrivée après l'échec de la plus récente, ne le cache pas", async () => {
    const [first, second] = await twoLoads();
    second.reject(new Error("panne de lecture."));
    await settle();
    expect(getState().digestUnreadable).toBe("panne de lecture.");
    first.resolve(digest());
    await settle();
    expect(getState().digestUnreadable).toBe("panne de lecture.");
  });

  it("l'échec de la demande d'ouverture, arrivé après un événement, ne dit pas la Synthèse illisible", async () => {
    engine.holdState = true;
    await open();
    const fresh = digest({ entries: [entry("a", 100), entry("b", 200), entry("c", 300)] });
    engine.events?.digest(fresh);
    engine.states.shift()?.reject(new Error("panne de lecture."));
    await settle();
    expect(getState().digestUnreadable).toBeNull();
    expect(getState().digest).toBe(fresh);
  });

  it("un état pris avant l'écriture du repère, arrivé après, ne rallume pas le non-lu", async () => {
    await open();
    showDigest();
    const run = runDigest();
    engine.seenReplies.shift()?.resolve(digest({ seen: 200 }));
    await settle();
    expect(unread()).toBe(0);
    // La réponse d'« Actualiser » porte encore l'ancien repère.
    engine.runs.shift()?.resolve(digest({ seen: 100, lastRun: { ts: 250, error: null, found: false } }));
    await run;
    expect(getState().digest.seen).toBe(200);
    expect(unread()).toBe(0);
    expect(engine.seen).toEqual([200]);
  });

  it("la réponse à l'état demandé à l'ouverture est laissée quand un événement est arrivé entre-temps", async () => {
    engine.holdState = true;
    await open();
    const fresh = digest({ entries: [entry("a", 100), entry("b", 200), entry("c", 300)] });
    engine.events?.digest(fresh);
    engine.states.shift()?.resolve(digest());
    await settle();
    expect(getState().digest).toBe(fresh);
  });

  it("un événement illisible pendant la demande d'ouverture ne fait pas laisser sa réponse", async () => {
    engine.holdState = true;
    await open();
    engine.events?.digest({ enabled: true } as DigestState);
    const reply = digest();
    engine.states.shift()?.resolve(reply);
    await settle();
    expect(getState().digest).toBe(reply);
  });

  it("le moteur répond au repère sans l'avoir pris : la vue rouverte le redemande", async () => {
    await open();
    showDigest();
    engine.seenReplies.shift()?.resolve(digest({ seen: 100 }));
    await settle();
    expect(unread()).toBe(1);
    showDigest();
    expect(engine.seen).toEqual([200, 200]);
  });

  it("le refus tardif d'un ancien repère, le récent accepté : ni message, ni renvoi", async () => {
    await open();
    showDigest();
    const three = [entry("a", 100), entry("b", 200), entry("c", 300)];
    engine.events?.digest(digest({ entries: three }));
    const [first, second] = engine.seenReplies;
    const before = getState().toast;
    second.resolve(digest({ entries: three, seen: 300 }));
    await settle();
    first.reject("trop tard.");
    await settle();
    expect(getState().toast).toBe(before);
    expect(unread()).toBe(0);
    expect(engine.seen).toEqual([200, 300]);
  });

  it("le refus d'un ancien repère pendant que le récent attend : le récent ne repart pas en double", async () => {
    await open();
    showDigest();
    const three = [entry("a", 100), entry("b", 200), entry("c", 300)];
    engine.events?.digest(digest({ entries: three }));
    const before = getState().toast;
    engine.seenReplies[0].reject("trop tard.");
    await settle();
    expect(getState().toast).toBe(before);
    // Un événement de plus, le récent toujours en vol : rien ne repart.
    engine.events?.digest(digest({ entries: three, running: true }));
    expect(engine.seen).toEqual([200, 300]);
  });

  it("le repère refusé alors que le moteur l'a déjà, d'après son événement : pas de message", async () => {
    await open();
    showDigest();
    const before = getState().toast;
    engine.events?.digest(digest({ seen: 200 }));
    engine.seenReplies.shift()?.reject("déjà écrit.");
    await settle();
    expect(getState().toast).toBe(before);
    expect(unread()).toBe(0);
  });

  // ------------------------------------------------------------ « Actualiser » et les événements

  it("« Actualiser » : sa réponse, plus ancienne qu'un événement reçu pendant l'exécution, est laissée", async () => {
    await open();
    const run = runDigest();
    const done = { entries: [entry("a", 100), entry("b", 200), entry("c", 300)], lastRun: { ts: 300, error: null, found: true } };
    // L'état de fin de l'exécution, puis une exécution programmée qui part aussitôt.
    engine.events?.digest(digest({ ...done, running: false }));
    engine.events?.digest(digest({ ...done, running: true }));
    // La réponse de la commande, prise à la fin de l'exécution, arrive après.
    engine.runs.shift()?.resolve(digest({ ...done, running: false }));
    await run;
    expect(getState().digest.running).toBe(true);
    expect(getState().digest.entries.map((e) => e.id)).toEqual(["a", "b", "c"]);
  });

  it("« Actualiser » refusé alors que le moteur a annoncé une exécution : le bouton reste occupé", async () => {
    await open();
    const run = runDigest();
    engine.events?.digest(digest({ running: true }));
    engine.runs.shift()?.reject("une synthèse est déjà en cours.");
    await run;
    expect(getState().digest.running).toBe(true);
    expect(getState().digestError).toBe("une synthèse est déjà en cours.");
  });

  it("« Actualiser » refusé après un événement illisible : le bouton revient", async () => {
    await open();
    const run = runDigest();
    engine.events?.digest({ enabled: true } as DigestState);
    engine.runs.shift()?.reject("refus.");
    await run;
    expect(getState().digest.running).toBe(false);
    expect(getState().digestError).toBe("refus.");
  });

  it("« Actualiser » refusé après un événement laissé, la session n'étant plus prête : le bouton revient", async () => {
    await open();
    const run = runDigest();
    engine.events?.session({ kind: "syncing", userId: "@moi:exemple.org" });
    engine.events?.digest(digest({ entries: [entry("a", 100), entry("b", 200), entry("c", 300)], running: true }));
    expect(getState().digest.entries).toHaveLength(2);
    engine.runs.shift()?.reject("refus.");
    await run;
    expect(getState().digest.running).toBe(false);
    expect(getState().digestError).toBe("refus.");
  });

  it("après un échec, l'annonce d'une nouvelle exécution efface l'erreur, même sans nouvelle date", async () => {
    await open();
    const run = runDigest();
    engine.runs.shift()?.reject("refus.");
    await run;
    expect(getState().digestError).toBe("refus.");
    engine.events?.digest(digest({ running: true }));
    expect(getState().digestError).toBeNull();
  });
});
