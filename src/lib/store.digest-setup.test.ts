// Assistant et réglages de la Synthèse (#1023), côté magasin : la saisie gardée à la fermeture, la
// clé qui ne reste nulle part, la clé exigée quand l'adresse change, le refus du moteur montré, la
// réponse tardive qui n'agit ni sur une fenêtre fermée ni sur un autre compte, le moteur de
// synthèse et son téléchargement, et tout vidé à la déconnexion. Un faux moteur répond quand
// l'essai le décide.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { NO_DIGEST } from "./digest";
import { buildBrief, NO_ANSWERS } from "./digest-brief";
import { KEY_NEEDED, NO_ENGINE } from "./digest-setup";
import type { Backend, BackendEvents, DigestConfig, DigestEntry, DigestState, Engine } from "./types";

interface Pending<Args> {
  args: Args;
  resolve: (value: unknown) => void;
  reject: (e: unknown) => void;
}

const engine = vi.hoisted(() => ({
  events: null as BackendEvents | null,
  initial: undefined as unknown,
  iterion: undefined as unknown,
  iterionFails: false,
  /** `iterionState` retenue : l'essai y répond quand il le décide. */
  holdIterion: false,
  iterions: [] as Pending<[]>[],
  /** `digestState` échoue avec ce message, comme sur une valeur illisible. */
  unreadable: null as string | null,
  states: 0,
  models: [] as Pending<[string, string | null]>[],
  previews: [] as Pending<[DigestConfig, string | null]>[],
  configures: [] as Pending<[DigestConfig, string | null]>[],
  disables: [] as Pending<[]>[],
  installs: [] as Pending<[]>[],
  /** Tout ce que la page a écrit dans le stockage du navigateur. */
  stored: [] as string[],
}));

vi.mock("./demo", () => {
  const held =
    <Args extends unknown[]>(list: Pending<Args>[]) =>
    (...args: Args) =>
      new Promise((resolve, reject) => list.push({ args, resolve, reject }));
  return {
    createDemoBackend: (): Backend =>
      new Proxy(
        {
          mode: "demo",
          on: async (next: BackendEvents) => {
            engine.events = next;
            return () => {};
          },
          sessionState: async () => ({ kind: "ready", userId: "@moi:exemple.org", displayName: "Moi", avatar: null, verified: true }),
          roomsSnapshot: async () => ({ teams: [], channels: [], sections: [], sectionOrder: [] }),
          threadsParticipated: async () => ({ items: [], loading: false }),
          savedMessages: async () => [],
          digestState: async () => {
            if (engine.unreadable !== null) throw new Error(engine.unreadable);
            return engine.initial;
          },
          digestModels: held(engine.models),
          digestPreview: held(engine.previews),
          digestConfigure: held(engine.configures),
          digestDisable: held(engine.disables),
          iterionState: async () => {
            engine.states++;
            if (engine.iterionFails) throw new Error("dossier illisible.");
            if (engine.holdIterion) return new Promise((resolve, reject) => engine.iterions.push({ args: [], resolve, reject }));
            return engine.iterion;
          },
          iterionInstall: held(engine.installs),
        } as Record<string, unknown>,
        { get: (target, name: string) => (name in target ? target[name] : async () => undefined) },
      ) as unknown as Backend,
  };
});

const {
  checkDigestService,
  closeDigestSetup,
  closeModal,
  digestKeyEdited,
  disableDigest,
  editDigestDraft,
  enterDemo,
  getState,
  digestAsksBeforeLeaving,
  digestWindowGone,
  installEngine,
  openDigestSetup,
  openModal,
  rebuildDigestBrief,
  retryDigest,
  saveDigest,
  setDigestQuestion,
  setState,
  tryDigest,
} = await import("./store");

const KEY = "CLE-SECRETE-1023";
const URL_A = "https://modeles.exemple.fr/v1";
const URL_B = "https://modeles.exemple.fr/v2";

const CONFIG: DigestConfig = {
  service: { baseUrl: URL_A, model: "modele", effort: "high" },
  scope: { kind: "selected", rooms: ["a"] },
  brief: "Ma consigne.",
  answers: NO_ANSWERS,
  schedule: { kind: "every", hours: 2 },
  banner: true,
};
/** La Synthèse proposée, pas encore activée. */
const offered = (): DigestState => ({ ...NO_DIGEST, available: true });
/** La Synthèse activée, sa clé rangée pour `URL_A`. */
const enabled = (over: Partial<DigestState> = {}): DigestState => ({
  ...NO_DIGEST,
  available: true,
  enabled: true,
  hasKey: true,
  config: CONFIG,
  ...over,
});
const INSTALLED: Engine = { supported: true, version: "1.2.3", size: 96_000_000, installed: true };
const ABSENT: Engine = { ...INSTALLED, installed: false };
const entry = (id: string): DigestEntry => ({
  id,
  ts: 1000,
  title: "Essai",
  items: [],
  from: 0,
  to: 1000,
  rooms: 1,
  messages: 2,
  truncated: false,
});

const settle = () => vi.advanceTimersByTimeAsync(0);
/** Le brouillon que donnent ces réglages : de quoi défaire un changement. */
const draftOf = (config: DigestConfig) => ({
  baseUrl: config.service.baseUrl,
  model: config.service.model,
  scope: config.scope.kind,
  rooms: config.scope.kind === "selected" ? config.scope.rooms : [],
  brief: config.brief,
  briefEdited: true,
  answers: config.answers,
  schedule: config.schedule,
});
const setup = () => {
  const current = getState().digestSetup;
  if (!current) throw new Error("aucune fenêtre de la Synthèse en mémoire");
  return current;
};

async function open(initial: DigestState = offered(), iterion: Engine = INSTALLED) {
  engine.initial = initial;
  engine.iterion = iterion;
  const started = enterDemo();
  await vi.advanceTimersByTimeAsync(2_000);
  await started;
}

/** Ouvre l'assistant et le remplit : de quoi activer. */
async function fill() {
  openDigestSetup();
  await settle();
  editDigestDraft({ consent: true, baseUrl: URL_A, model: "modele", rooms: ["a"], step: 5 });
}

describe("assistant et réglages de la Synthèse (#1023)", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    vi.stubGlobal("window", globalThis);
    vi.stubGlobal("document", { hasFocus: () => true });
    const storage = () => ({
      getItem: () => null,
      setItem: (key: string, value: string) => void engine.stored.push(`${key}=${value}`),
      removeItem: () => {},
    });
    vi.stubGlobal("localStorage", storage());
    vi.stubGlobal("sessionStorage", storage());
    vi.spyOn(console, "warn").mockImplementation(() => {});
    engine.events = null;
    engine.iterionFails = false;
    engine.holdIterion = false;
    engine.iterions.length = 0;
    engine.unreadable = null;
    engine.states = 0;
    for (const list of [engine.models, engine.previews, engine.configures, engine.disables, engine.installs]) list.length = 0;
    engine.stored.length = 0;
  });

  afterEach(() => {
    // Le moteur du module survit à l'essai : la session quittée, le suivant repart de rien.
    engine.events?.session({ kind: "loggedOut", error: null });
    // Ni le message bref ni la phrase dite d'un essai ne passent au suivant, quel que soit l'ordre.
    setState({ toast: null, spoken: null });
    vi.clearAllTimers();
    vi.useRealTimers();
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  // ------------------------------------------------------------------ ouverture

  it("la fonction pas proposée par le moteur : rien ne s'ouvre", async () => {
    await open(NO_DIGEST);
    openDigestSetup();
    expect(getState().modal).toBeNull();
    expect(getState().digestSetup).toBeNull();
  });

  it("pas encore activée : l'assistant, à sa première étape, et l'état du moteur de synthèse demandé", async () => {
    await open(offered(), ABSENT);
    openDigestSetup();
    expect(getState().modal).toBe("digest");
    expect(setup()).toMatchObject({ kind: "setup", models: null, checking: false, saving: false, error: null, trial: { kind: "idle" } });
    expect(setup().draft).toMatchObject({ step: 0, consent: false, baseUrl: "", model: "", brief: buildBrief(NO_ANSWERS) });
    await settle();
    expect(getState().digestEngine).toEqual({ state: ABSENT, download: null, error: null });
  });

  it("activée : les réglages, partis de ce que le moteur garde", async () => {
    await open(enabled());
    openDigestSetup();
    expect(setup().kind).toBe("settings");
    expect(setup().draft).toMatchObject({ baseUrl: URL_A, model: "modele", rooms: ["a"], brief: "Ma consigne.", schedule: { kind: "every", hours: 2 } });
  });

  // ------------------------------------------------------------------ saisie

  it("la consigne suit les réponses, jusqu'à ce qu'elle soit modifiée à la main ; « Reconstruire » la leur rend", async () => {
    await open();
    openDigestSetup();
    const answers = { ...NO_ANSWERS, role: "Juriste", matters: ["decisions"] };
    editDigestDraft({ answers });
    expect(setup().draft.brief).toBe(buildBrief(answers));

    editDigestDraft({ brief: "À ma façon.", briefEdited: true });
    const more = { ...answers, ignore: ["chatter"] };
    editDigestDraft({ answers: more });
    expect(setup().draft.brief).toBe("À ma façon.");

    rebuildDigestBrief();
    expect(setup().draft.brief).toBe(buildBrief(more));
    editDigestDraft({ answers: { ...more, length: "detailed" } });
    expect(setup().draft.brief).toBe(buildBrief({ ...more, length: "detailed" }));
  });

  it("l'assistant fermé puis rouvert retrouve la saisie et son étape ; les réglages repartent du moteur", async () => {
    await open();
    openDigestSetup();
    const answers = { ...NO_ANSWERS, role: "Juriste" };
    editDigestDraft({ consent: true, baseUrl: URL_A, model: "modele", answers, step: 3 });
    const draft = setup().draft;
    closeModal();
    expect(getState().modal).toBeNull();
    openDigestSetup();
    expect(getState().modal).toBe("digest");
    expect(setup().draft).toEqual(draft);
    expect(setup().draft).toMatchObject({ step: 3, baseUrl: URL_A, answers });

    // Les réglages, eux, ne gardent pas un changement abandonné.
    engine.events?.digest(enabled());
    closeModal();
    openDigestSetup();
    editDigestDraft({ model: "autre" });
    closeModal();
    openDigestSetup();
    expect(setup().draft.model).toBe("modele");
  });

  // ------------------------------------------------------------------ la clé

  it("la clé part au moteur avec chaque demande, et ne reste ni dans l'état ni dans le stockage du navigateur", async () => {
    await open();
    await fill();
    const held = () => `${JSON.stringify(getState())}\n${engine.stored.join("\n")}`;

    void checkDigestService(KEY);
    expect(engine.models[0].args).toEqual([URL_A, KEY]);
    expect(held()).not.toContain(KEY);
    engine.models[0].resolve(["modele"]);
    await settle();

    void tryDigest(KEY);
    expect(engine.previews[0].args[1]).toBe(KEY);
    engine.previews[0].resolve(null);
    await settle();
    expect(held()).not.toContain(KEY);

    void saveDigest(KEY);
    expect(engine.configures[0].args[1]).toBe(KEY);
    expect(held()).not.toContain(KEY);
    closeModal();
    openDigestSetup();
    expect(held()).not.toContain(KEY);
    engine.configures[0].resolve(enabled());
    await settle();
    expect(held()).not.toContain(KEY);
    // Le témoin : le reste de la saisie, lui, est bien dans l'état relu.
    expect(held()).toContain(URL_A);
  });

  it("première activation sans clé : refusée avant le moteur, et dite", async () => {
    await open();
    await fill();
    void saveDigest("  ");
    await settle();
    expect(engine.configures).toHaveLength(0);
    expect(setup()).toMatchObject({ saving: false, error: KEY_NEEDED });
    expect(getState().modal).toBe("digest");
  });

  it("l'adresse inchangée : le champ vide garde la clé rangée (`null`) ; l'adresse changée : la clé est exigée partout", async () => {
    await open(enabled());
    openDigestSetup();
    void saveDigest("");
    expect(engine.configures).toHaveLength(1);
    expect(engine.configures[0].args[1]).toBeNull();
    engine.configures[0].reject("refus.");
    await settle();

    editDigestDraft({ baseUrl: URL_B });
    void saveDigest("");
    await settle();
    expect(engine.configures).toHaveLength(1);
    expect(setup().error).toBe(KEY_NEEDED);
    void checkDigestService("");
    await settle();
    expect(engine.models).toHaveLength(0);
    expect(setup()).toMatchObject({ checking: false, modelsError: KEY_NEEDED });
    void tryDigest("");
    await settle();
    expect(engine.previews).toHaveLength(0);
    expect(setup().trial).toEqual({ kind: "error", text: KEY_NEEDED });

    // La clé redonnée, tout repart, vers la nouvelle adresse.
    void saveDigest(KEY);
    expect(engine.configures).toHaveLength(2);
    expect(engine.configures[1].args[0].service.baseUrl).toBe(URL_B);
    expect(engine.configures[1].args[1]).toBe(KEY);
  });

  // ------------------------------------------------------------------ activer, enregistrer

  it("« Activer » : les réglages saisis partent sans bannière ; acceptés, la fenêtre se ferme sur la vue « Synthèse »", async () => {
    await open();
    await fill();
    editDigestDraft({ schedule: { kind: "daily", at: "07:30" } });
    const done = saveDigest(KEY);
    expect(setup().saving).toBe(true);
    expect(engine.configures[0].args[0]).toEqual({
      service: { baseUrl: URL_A, model: "modele", effort: null },
      scope: { kind: "selected", rooms: ["a"] },
      brief: buildBrief(NO_ANSWERS),
      answers: NO_ANSWERS,
      schedule: { kind: "daily", at: "07:30" },
      banner: false,
    });
    // Un second clic pendant l'attente ne repart pas.
    void saveDigest(KEY);
    expect(engine.configures).toHaveLength(1);

    engine.configures[0].resolve(enabled());
    await done;
    expect(getState().modal).toBeNull();
    expect(getState().view).toBe("digest");
    expect(getState().digest.enabled).toBe(true);
    expect(getState().digestSetup).toBeNull();
  });

  it("le moteur refuse : son message reste dans la fenêtre, qui ne se ferme pas ; une saisie l'efface", async () => {
    await open();
    await fill();
    const done = saveDigest(KEY);
    engine.configures[0].reject("l’adresse du service doit commencer par https://.");
    await done;
    expect(getState().modal).toBe("digest");
    expect(setup()).toMatchObject({ saving: false, error: "l’adresse du service doit commencer par https://." });
    expect(getState().digest.enabled).toBe(false);
    expect(getState().view).toBe("channel");

    editDigestDraft({ baseUrl: URL_B });
    expect(setup().error).toBeNull();
  });

  it("une réponse illisible du moteur est un refus, pas une activation", async () => {
    await open();
    await fill();
    const done = saveDigest(KEY);
    engine.configures[0].resolve({ enabled: true });
    await done;
    expect(setup().error).toBe("réponse du moteur illisible.");
    expect(getState().digest.enabled).toBe(false);
  });

  it("« Enregistrer » : la fenêtre se ferme, un message le dit, la vue ne change pas, l'effort rangé est gardé", async () => {
    await open(enabled());
    openDigestSetup();
    editDigestDraft({ schedule: { kind: "every", hours: 4 } });
    const done = saveDigest("");
    expect(engine.configures[0].args[0].service.effort).toBe("high");
    const saved = enabled({ config: { ...CONFIG, schedule: { kind: "every", hours: 4 } } });
    engine.configures[0].resolve(saved);
    await done;
    expect(getState().modal).toBeNull();
    expect(getState().view).toBe("channel");
    expect(getState().toast).toBe("Réglages de la Synthèse enregistrés.");
    expect(getState().digest).toEqual(saved);
  });

  // ------------------------------------------------------------------ réponses tardives

  it("la fenêtre fermée avant l'acceptation : la Synthèse est activée, mais rien ne se ferme ni ne s'ouvre à sa place", async () => {
    await open();
    await fill();
    const done = saveDigest(KEY);
    closeModal();
    openModal("account");
    engine.configures[0].resolve(enabled());
    await done;
    expect(getState().modal).toBe("account");
    expect(getState().view).toBe("channel");
    expect(getState().digest.enabled).toBe(true);
    // La saisie est devenue les réglages : l'assistant ne la garde plus.
    expect(getState().digestSetup).toBeNull();
  });

  it("un refus arrivé après la fermeture ne s'affiche pas dans la fenêtre rouverte", async () => {
    await open();
    await fill();
    const done = saveDigest(KEY);
    closeModal();
    openDigestSetup();
    engine.configures[0].reject("trop tard.");
    await done;
    expect(setup()).toMatchObject({ saving: false, error: null });
  });

  it("les modèles d'une vérification dépassée sont laissés : fenêtre rouverte, ou adresse changée entre-temps", async () => {
    await open();
    await fill();
    const first = checkDigestService(KEY);
    closeModal();
    openDigestSetup();
    engine.models[0].resolve(["ancien"]);
    await first;
    expect(setup()).toMatchObject({ models: null, checking: false, modelsError: null });

    const second = checkDigestService(KEY);
    expect(setup().checking).toBe(true);
    editDigestDraft({ baseUrl: URL_B });
    expect(setup().checking).toBe(false);
    engine.models[1].resolve(["de-l-ancienne-adresse"]);
    await second;
    expect(setup().models).toBeNull();

    const third = checkDigestService(KEY);
    editDigestDraft({ baseUrl: URL_A });
    engine.models[2].reject("refus de l’ancienne adresse.");
    await third;
    expect(setup().modelsError).toBeNull();
  });

  it("la fenêtre fermée, sans être rouverte : ni les modèles ni l'essai arrivés ensuite n'entrent en mémoire, et rien n'est annoncé", async () => {
    await open();
    await fill();
    const checking = checkDigestService(KEY);
    const trying = tryDigest(KEY);
    closeModal();
    engine.models[0].resolve(["tardif-1", "tardif-2", "tardif-3"]);
    engine.previews[0].resolve(entry("tardive"));
    await checking;
    await trying;
    expect(setup().models).toBeNull();
    expect(setup().trial).toEqual({ kind: "running" });
    expect(getState().spoken).not.toBe("Service vérifié\u00a0: 3 modèles proposés.");
    // Rouverte, la fenêtre repart sans attente en cours.
    openDigestSetup();
    expect(setup()).toMatchObject({ checking: false, models: null, trial: { kind: "idle" } });
  });

  it("une synthèse d'essai arrivée après la fermeture n'entre pas dans la fenêtre rouverte", async () => {
    await open();
    await fill();
    const done = tryDigest(KEY);
    closeModal();
    openDigestSetup();
    engine.previews[0].resolve(entry("tardive"));
    await done;
    expect(setup().trial).toEqual({ kind: "idle" });
  });

  it("un autre compte : ni l'acceptation ni les modèles du compte quitté n'y entrent", async () => {
    await open();
    await fill();
    const saving = saveDigest(KEY);
    const checking = checkDigestService(KEY);
    engine.events?.session({ kind: "loggedOut", error: null });
    expect(getState().digestSetup).toBeNull();
    engine.events?.session({ kind: "ready", userId: "@autre:exemple.org", displayName: "Autre", avatar: null, verified: true });
    engine.initial = offered();
    await settle();
    openDigestSetup();
    engine.configures[0].resolve(enabled());
    engine.models[0].resolve(["modele-du-compte-quitte"]);
    await saving;
    await checking;
    expect(getState().digest.enabled).toBe(false);
    expect(getState().modal).toBe("digest");
    expect(setup()).toMatchObject({ kind: "setup", models: null, saving: false });
    expect(setup().draft.baseUrl).toBe("");
  });

  // ------------------------------------------------------------------ vérifier, essayer

  it("« Vérifier » : les modèles du service, relus ; une liste vide ou un refus sont dits, et le modèle reste à saisir", async () => {
    await open();
    await fill();
    const first = checkDigestService(KEY);
    expect(setup().checking).toBe(true);
    engine.models[0].resolve(["m1", "m1", "m2", 3]);
    await first;
    expect(setup()).toMatchObject({ checking: false, models: ["m1", "m2"], modelsError: null });
    expect(getState().spoken).toBe("Service vérifié\u00a0: 2 modèles proposés.");

    const second = checkDigestService(KEY);
    engine.models[1].resolve([]);
    await second;
    expect(setup()).toMatchObject({ models: null, modelsError: "le service ne propose aucun modèle utilisable." });

    const third = checkDigestService(KEY);
    expect(setup().modelsError).toBeNull();
    engine.models[2].reject("le service a refusé la clé (401).");
    await third;
    expect(setup()).toMatchObject({ checking: false, models: null, modelsError: "le service a refusé la clé (401)." });
  });

  it("« Essayer » : une synthèse d'essai, « rien à signaler », ou l'erreur ; jamais dans les synthèses gardées", async () => {
    await open();
    await fill();
    const first = tryDigest(KEY);
    expect(setup().trial).toEqual({ kind: "running" });
    void tryDigest(KEY);
    expect(engine.previews).toHaveLength(1);
    engine.previews[0].resolve(entry("essai"));
    await first;
    expect(setup().trial).toEqual({ kind: "entry", entry: entry("essai") });
    expect(getState().digest.entries).toEqual([]);

    const second = tryDigest(KEY);
    engine.previews[1].resolve(null);
    await second;
    expect(setup().trial).toEqual({ kind: "empty" });

    const third = tryDigest(KEY);
    engine.previews[2].reject("le modèle ne répond pas.");
    await third;
    expect(setup().trial).toEqual({ kind: "error", text: "le modèle ne répond pas." });

    // Une synthèse d'essai mal formée ne sera pas dessinée : elle viderait la page.
    const fourth = tryDigest(KEY);
    engine.previews[3].resolve({ id: "x", items: [{ sources: [{}] }] });
    await fourth;
    expect(setup().trial).toEqual({ kind: "error", text: "réponse du moteur illisible." });
  });

  // ------------------------------------------------------------------ désactiver

  it("« Désactiver et effacer » : la Synthèse quitte l'écran et la mémoire ; refusée, le message reste", async () => {
    await open(enabled({ entries: [entry("a")] }));
    openDigestSetup();
    const refused = disableDigest();
    expect(setup().saving).toBe(true);
    engine.disables[0].reject("base verrouillée.");
    await refused;
    expect(setup()).toMatchObject({ saving: false, error: "base verrouillée." });
    expect(getState().digest.enabled).toBe(true);

    const done = disableDigest();
    engine.disables[1].resolve(offered());
    await done;
    expect(getState().modal).toBeNull();
    expect(getState().digest).toEqual(offered());
    expect(getState().digestSetup).toBeNull();
    expect(getState().toast).toBe("Synthèse désactivée\u00a0: réglages, clé et synthèses effacés.");
    // L'entrée du menu rouvre l'assistant, vierge.
    openDigestSetup();
    expect(setup()).toMatchObject({ kind: "setup", draft: { step: 0, baseUrl: "" } });
  });

  // ------------------------------------------------------------------ moteur de synthèse

  it("le téléchargement : l'avancée annoncée par le moteur, puis le moteur installé ; un second clic ne repart pas", async () => {
    await open(offered(), ABSENT);
    openDigestSetup();
    await settle();
    // Hors d'un téléchargement, une avancée ne dit rien.
    engine.events?.iterionProgress({ downloaded: 10, total: 100 });
    expect(getState().digestEngine.download).toBeNull();

    const done = installEngine();
    void installEngine();
    expect(engine.installs).toHaveLength(1);
    expect(getState().digestEngine.download).toEqual({ percent: null });
    engine.events?.iterionProgress({ downloaded: 24_000_000, total: 96_000_000 });
    expect(getState().digestEngine.download).toEqual({ percent: 25 });
    engine.events?.iterionProgress({ downloaded: 96_000_000, total: 96_000_000 });
    expect(getState().digestEngine.download).toEqual({ percent: 100 });

    // La fenêtre fermée, le téléchargement continue et son résultat entre en mémoire.
    closeModal();
    engine.installs[0].resolve(INSTALLED);
    await done;
    expect(getState().digestEngine).toEqual({ state: INSTALLED, download: null, error: null });
    expect(getState().spoken).toBe("Moteur de synthèse téléchargé.");
  });

  it("le téléchargement échoue : l'erreur est gardée, le moteur reste à télécharger, et un nouvel essai l'efface", async () => {
    await open(offered(), ABSENT);
    openDigestSetup();
    await settle();
    const failed = installEngine();
    engine.events?.iterionProgress({ downloaded: 48_000_000, total: 96_000_000 });
    engine.installs[0].reject("le téléchargement a été interrompu.");
    await failed;
    expect(getState().digestEngine).toEqual({ state: ABSENT, download: null, error: "le téléchargement a été interrompu." });

    void installEngine();
    expect(getState().digestEngine).toEqual({ state: ABSENT, download: { percent: null }, error: null });
  });

  it("l'état du moteur de synthèse illisible : l'erreur est dite, pas un moteur absent", async () => {
    engine.iterionFails = true;
    await open(offered(), ABSENT);
    openDigestSetup();
    await settle();
    expect(getState().digestEngine).toEqual({ state: null, download: null, error: "dossier illisible." });
  });

  // ------------------------------------------------------------------ déconnexion

  it("à la déconnexion, la saisie, les réponses du moteur et l'état du moteur de synthèse quittent la mémoire", async () => {
    await open(offered(), ABSENT);
    await fill();
    const installing = installEngine();
    engine.events?.session({ kind: "loggedOut", error: null });
    expect(getState().digestSetup).toBeNull();
    expect(getState().digestEngine).toBe(NO_ENGINE);
    expect(getState().modal).toBeNull();

    // Le téléchargement fini après coup ne remet rien en mémoire, et son avancée non plus.
    engine.events?.iterionProgress({ downloaded: 1, total: 2 });
    engine.installs[0].resolve(INSTALLED);
    await installing;
    expect(getState().digestEngine).toBe(NO_ENGINE);
  });

  // ------------------------------------------------ un résultat ne vaut que pour sa saisie

  /** Chaque saisie dont l'essai dépend, et la clé, qui n'entre pas dans le magasin. */
  const TRIAL_INPUTS: [string, () => void][] = [
    ["l'adresse", () => editDigestDraft({ baseUrl: URL_B })],
    ["le modèle", () => editDigestDraft({ model: "autre-modele" })],
    ["les canaux cochés", () => editDigestDraft({ rooms: ["a", "b"] })],
    ["« tous mes canaux »", () => editDigestDraft({ scope: "all" })],
    ["la consigne", () => editDigestDraft({ brief: "Autre consigne.", briefEdited: true })],
    ["« Reconstruire »", () => rebuildDigestBrief()],
    ["le rythme", () => editDigestDraft({ schedule: { kind: "daily", at: "09:00" } })],
    ["une réponse, la consigne retouchée", () => editDigestDraft({ answers: { ...NO_ANSWERS, role: "Juriste" } })],
    ["la clé", () => digestKeyEdited(true)],
    ["la clé vidée", () => digestKeyEdited(false)],
  ];

  for (const [what, change] of TRIAL_INPUTS) {
    it(`l'essai montré s'efface quand change ${what}`, async () => {
      await open();
      await fill();
      editDigestDraft({ brief: "Ma consigne.", briefEdited: true });
      const done = tryDigest(KEY);
      engine.previews[0].resolve(entry("essai"));
      await done;
      expect(setup().trial.kind).toBe("entry");
      change();
      expect(setup().trial).toEqual({ kind: "idle" });
    });

    it(`l'essai en cours, puis change ${what} : sa réponse est laissée, sans rester « en cours », et un nouvel essai part`, async () => {
      await open();
      await fill();
      editDigestDraft({ brief: "Ma consigne.", briefEdited: true });
      const done = tryDigest(KEY);
      expect(setup().trial).toEqual({ kind: "running" });
      change();
      expect(setup().trial).toEqual({ kind: "idle" });
      engine.previews[0].resolve(entry("perimee"));
      await done;
      expect(setup().trial).toEqual({ kind: "idle" });
      void tryDigest(KEY);
      expect(engine.previews).toHaveLength(2);
      expect(setup().trial).toEqual({ kind: "running" });
    });
  }

  it("le refus d'un essai dépassé ne s'affiche pas sous la nouvelle saisie", async () => {
    await open();
    await fill();
    const done = tryDigest(KEY);
    editDigestDraft({ baseUrl: URL_B });
    engine.previews[0].reject("refus de l’ancienne adresse.");
    await done;
    expect(setup().trial).toEqual({ kind: "idle" });
  });

  it("un essai dépassé, arrivé après un essai plus récent, n'efface pas le résultat de celui-ci", async () => {
    await open();
    await fill();
    const first = tryDigest(KEY);
    editDigestDraft({ baseUrl: URL_B });
    const second = tryDigest(KEY);
    engine.previews[1].resolve(entry("pour-b"));
    await second;
    engine.previews[0].resolve(entry("pour-a"));
    await first;
    expect(setup().trial).toEqual({ kind: "entry", entry: entry("pour-b") });
  });

  it("une saisie que la demande d'essai n'emporte pas le laisse : l'étape, le consentement", async () => {
    await open();
    await fill();
    editDigestDraft({ brief: "Ma consigne.", briefEdited: true });
    const done = tryDigest(KEY);
    engine.previews[0].resolve(entry("essai"));
    await done;
    editDigestDraft({ step: 3 });
    editDigestDraft({ consent: false });
    expect(setup().trial.kind).toBe("entry");
  });

  it("« Vérifier » pendant un essai ne l'annule pas : l'essai aboutit, et ne reste pas « en cours »", async () => {
    await open(enabled());
    openDigestSetup();
    const trying = tryDigest("");
    const checking = checkDigestService("");
    engine.models[0].resolve(["modele"]);
    await checking;
    engine.previews[0].resolve(entry("essai"));
    await trying;
    expect(setup().trial).toEqual({ kind: "entry", entry: entry("essai") });
    expect(setup().models).toEqual(["modele"]);
  });

  it("la clé corrigée pendant « Vérifier » : la réponse pour l'ancienne est laissée, et un second clic part avec la nouvelle", async () => {
    await open();
    await fill();
    const first = checkDigestService("CLE-UN");
    expect(setup().checking).toBe(true);
    digestKeyEdited(true);
    expect(setup().checking).toBe(false);
    const second = checkDigestService("CLE-DEUX");
    expect(engine.models.map((m) => m.args[1])).toEqual(["CLE-UN", "CLE-DEUX"]);
    engine.models[0].resolve(["de-la-cle-un"]);
    await first;
    expect(setup().models).toBeNull();
    engine.models[1].resolve(["de-la-cle-deux"]);
    await second;
    expect(setup().models).toEqual(["de-la-cle-deux"]);
    // La clé changée après coup : ces modèles ne sont plus ceux de la saisie.
    digestKeyEdited(true);
    expect(setup().models).toBeNull();
  });

  it("la clé corrigée pendant « Vérifier », sans nouveau clic : les modèles de l'ancienne clé ne sont pas proposés", async () => {
    await open();
    await fill();
    const done = checkDigestService("CLE-UN");
    digestKeyEdited(true);
    engine.models[0].resolve(["de-la-cle-un"]);
    await done;
    expect(setup()).toMatchObject({ models: null, checking: false, modelsError: null });
  });

  it("« Vérifier » cliqué deux fois : une seule demande", async () => {
    await open();
    await fill();
    void checkDigestService(KEY);
    void checkDigestService(KEY);
    expect(engine.models).toHaveLength(1);
  });

  it("les modèles proposés se retrouvent à la réouverture de l'assistant, avec le reste de la saisie", async () => {
    await open();
    await fill();
    const done = checkDigestService(KEY);
    engine.models[0].resolve(["m1", "m2"]);
    await done;
    closeModal();
    openDigestSetup();
    expect(setup().models).toEqual(["m1", "m2"]);
  });

  it("le refus tardif d'un essai, la fenêtre rouverte entre-temps, n'y entre pas", async () => {
    await open();
    await fill();
    const done = tryDigest(KEY);
    closeModal();
    openDigestSetup();
    engine.previews[0].reject("trop tard.");
    await done;
    expect(setup().trial).toEqual({ kind: "idle" });
  });

  // ------------------------------------------------ fermer, enregistrer, remplacer la fenêtre

  it("fermée pendant « Activer » : l'activation est dite ; refusée, le refus aussi", async () => {
    await open();
    await fill();
    const accepted = saveDigest(KEY);
    closeModal();
    engine.configures[0].resolve(enabled());
    await accepted;
    expect(getState().toast).toBe("Synthèse activée.");

    engine.events?.digest(offered());
    openDigestSetup();
    editDigestDraft({ consent: true, baseUrl: URL_A, model: "modele", rooms: ["a"] });
    const refused = saveDigest(KEY);
    closeModal();
    engine.configures[1].reject("base verrouillée.");
    await refused;
    expect(getState().toast).toBe("Synthèse\u00a0: réglages non enregistrés (base verrouillée.)");
  });

  it("fermée pendant « Enregistrer » : l'enregistrement est dit", async () => {
    await open(enabled());
    openDigestSetup();
    const done = saveDigest("");
    closeModal();
    engine.configures[0].resolve(enabled());
    await done;
    expect(getState().toast).toBe("Réglages de la Synthèse enregistrés.");
  });

  it("fermée pendant « Désactiver et effacer » : l'effacement est dit ; refusé, le refus aussi, sans fermer une autre fenêtre", async () => {
    await open(enabled());
    openDigestSetup();
    const refused = disableDigest();
    closeModal();
    engine.disables[0].reject("base verrouillée.");
    await refused;
    expect(getState().toast).toBe("Synthèse\u00a0: la désactivation a échoué (base verrouillée.)");

    openDigestSetup();
    const done = disableDigest();
    closeModal();
    openModal("account");
    engine.disables[1].resolve(offered());
    await done;
    expect(getState().toast).toBe("Synthèse désactivée\u00a0: réglages, clé et synthèses effacés.");
    expect(getState().modal).toBe("account");
    expect(getState().digest.enabled).toBe(false);
    expect(getState().digestSetup).toBeNull();
  });

  it("un autre compte : la désactivation acceptée du compte quitté n'y entre pas", async () => {
    await open(enabled());
    openDigestSetup();
    const done = disableDigest();
    engine.events?.session({ kind: "loggedOut", error: null });
    engine.initial = enabled({ seen: 7 });
    engine.events?.session({ kind: "ready", userId: "@autre:exemple.org", displayName: "Autre", avatar: null, verified: true });
    await settle();
    const before = getState().toast;
    engine.disables[0].resolve(offered());
    await done;
    expect(getState().digest).toEqual(enabled({ seen: 7 }));
    expect(getState().toast).toBe(before);
  });

  it("un autre compte : ni le refus d'« Activer » ni celui de « Désactiver » du compte quitté n'y sont dits", async () => {
    for (const [ask, pending] of [
      [() => saveDigest(""), engine.configures],
      [() => disableDigest(), engine.disables],
    ] as const) {
      await open(enabled());
      openDigestSetup();
      const done = ask();
      engine.events?.session({ kind: "loggedOut", error: null });
      engine.events?.session({ kind: "ready", userId: "@autre:exemple.org", displayName: "Autre", avatar: null, verified: true });
      await settle();
      setState({ toast: null });
      pending[pending.length - 1].reject("base verrouillée.");
      await done;
      expect(getState().toast).toBeNull();
    }
  });

  it("une saisie faite pendant « Enregistrer » : la fenêtre reste, et dit ce qui n'est pas enregistré", async () => {
    await open(enabled());
    openDigestSetup();
    setState({ toast: null });
    const done = saveDigest("");
    editDigestDraft({ schedule: { kind: "daily", at: "07:00" } });
    engine.configures[0].resolve(enabled());
    await done;
    expect(getState().modal).toBe("digest");
    expect(setup()).toMatchObject({ saving: false, draft: { schedule: { kind: "daily", at: "07:00" } } });
    expect(setup().notice).toMatch(/^Les réglages ont été enregistrés tels qu’ils étaient au clic\./);
    expect(getState().toast).toBeNull();
    // Enregistrer de nouveau prend la saisie, et ferme.
    const again = saveDigest("");
    expect(setup().notice).toBeNull();
    expect(engine.configures[1].args[0].schedule).toEqual({ kind: "daily", at: "07:00" });
    engine.configures[1].resolve(enabled());
    await again;
    expect(getState().modal).toBeNull();
  });

  it("la clé changée pendant « Activer » : l'assistant reste, la Synthèse activée avec la clé du clic", async () => {
    await open();
    await fill();
    const done = saveDigest(KEY);
    digestKeyEdited(true);
    engine.configures[0].resolve(enabled());
    await done;
    expect(getState().modal).toBe("digest");
    expect(getState().digest.enabled).toBe(true);
    expect(setup().notice).not.toBeNull();
    expect(getState().view).toBe("channel");
  });

  it("une saisie défaite avant la réponse n'en est pas une : la fenêtre se ferme", async () => {
    await open(enabled());
    openDigestSetup();
    const done = saveDigest("");
    editDigestDraft({ model: "autre" });
    editDigestDraft({ model: "modele" });
    editDigestDraft({ step: 2 });
    engine.configures[0].resolve(enabled());
    await done;
    expect(getState().modal).toBeNull();
  });

  it("rouverte pendant « Activer » : acceptée, la fenêtre devient les réglages rangés, sur une ouverture neuve", async () => {
    await open();
    await fill();
    const done = saveDigest(KEY);
    closeModal();
    openDigestSetup();
    const reopened = setup().opening;
    editDigestDraft({ baseUrl: URL_B });
    engine.configures[0].resolve(enabled());
    await done;
    expect(getState().modal).toBe("digest");
    expect(setup()).toMatchObject({ kind: "settings", draft: { baseUrl: URL_A, rooms: ["a"] } });
    // Une ouverture neuve : la fenêtre est remontée, la clé tapée dans la précédente n'y est plus.
    expect(setup().opening).toBeGreaterThan(reopened);
  });

  it("rouverte pendant « Enregistrer » : la fenêtre repart de ce qui vient d'être rangé, pas de l'état d'avant", async () => {
    await open(enabled({ config: { ...CONFIG, scope: { kind: "all", includeDirect: true } } }));
    openDigestSetup();
    editDigestDraft({ scope: "selected", rooms: ["a"] });
    const done = saveDigest("");
    closeDigestSetup();
    openDigestSetup();
    expect(setup().draft.scope).toBe("all");
    engine.configures[0].resolve(enabled());
    await done;
    expect(setup().draft).toMatchObject({ scope: "selected", rooms: ["a"] });
  });

  it("rouverte pendant « Désactiver et effacer » : effacée, la fenêtre redevient l'assistant", async () => {
    await open(enabled());
    openDigestSetup();
    const done = disableDigest();
    closeModal();
    openDigestSetup();
    expect(setup().kind).toBe("settings");
    engine.disables[0].resolve(offered());
    await done;
    expect(getState().modal).toBe("digest");
    expect(setup()).toMatchObject({ kind: "setup", draft: { baseUrl: "" } });
  });

  it("un événement reçu pendant « Enregistrer » est plus récent que sa réponse : elle ne l'écrase pas", async () => {
    await open(enabled());
    openDigestSetup();
    const done = saveDigest("");
    engine.events?.digest(enabled({ entries: [entry("ecrite-apres")] }));
    engine.configures[0].resolve(enabled());
    await done;
    expect(getState().digest.entries.map((e) => e.id)).toEqual(["ecrite-apres"]);
    expect(getState().modal).toBeNull();
  });

  it("un événement reçu pendant « Désactiver et effacer » est plus récent que sa réponse", async () => {
    await open(enabled());
    openDigestSetup();
    const done = disableDigest();
    engine.events?.digest(offered());
    engine.events?.digest(enabled({ entries: [entry("reactivee")] }));
    engine.disables[0].resolve(offered());
    await done;
    expect(getState().digest.enabled).toBe(true);
  });

  it("« Activer » accepté : l'activation est annoncée aux lecteurs d'écran", async () => {
    await open();
    await fill();
    const done = saveDigest(KEY);
    engine.configures[0].resolve(enabled());
    await done;
    expect(getState().spoken).toBe("Synthèse activée.");
  });

  // ------------------------------------------------ une fenêtre ordinaire, et sa question

  /** Les actions du menu de l'app, sur Mac : elles ouvriraient autre chose à la demande de l'agent. */
  const MENU = ["about", "welcome", "shortcuts", "settings", "switcher", "find"];

  for (const action of MENU) {
    it(`menu « ${action} » : la fenêtre a une saisie à perdre, elle pose sa question et rien ne s'ouvre ; sans rien à perdre, la cible s'ouvre`, async () => {
      await open();
      await fill();
      let asked = 0;
      setDigestQuestion(() => {
        asked++;
        return true;
      });
      engine.events?.menu(action);
      expect(getState().modal).toBe("digest");
      expect(asked).toBe(1);
      setDigestQuestion(() => false);
      engine.events?.menu(action);
      expect(getState().modal).not.toBe("digest");
      expect(getState().modal).not.toBeNull();
      setDigestQuestion(null);
    });
  }

  it("la question n'est posée que pour la fenêtre de la Synthèse : une autre fenêtre ouverte, le menu passe sans la consulter", async () => {
    await open();
    openModal("account");
    let asked = 0;
    setDigestQuestion(() => {
      asked++;
      return true;
    });
    expect(digestAsksBeforeLeaving()).toBe(false);
    engine.events?.menu("about");
    expect(getState().modal).toBe("about");
    expect(asked).toBe(0);
    setDigestQuestion(null);
  });

  it("rien d'autre ne consulte la question : ce qui remplace ou ferme une fenêtre remplace ou ferme celle-ci, en entier", async () => {
    await open();
    await fill();
    let asked = 0;
    setDigestQuestion(() => {
      asked++;
      return true;
    });
    setState({ forwarding: { roomId: "r" } as never, modal: "forward-message", modalRoom: "r" });
    expect(getState()).toMatchObject({ modal: "forward-message", modalRoom: "r", forwarding: { roomId: "r" } });
    openDigestSetup();
    closeModal();
    expect(getState().modal).toBeNull();
    expect(asked).toBe(0);
    setDigestQuestion(null);
  });

  it("la fenêtre partie de l'écran, une clé tapée dans l'assistant : c'est dit, et « tapée » comme « à retaper » repartent de zéro", async () => {
    await open();
    await fill();
    digestKeyEdited(true);
    setState({ toast: null });
    openModal("switcher");
    digestWindowGone();
    expect(getState().toast).toBe("L’assistant de la Synthèse s’est fermé\u00a0: la clé tapée n’a pas été gardée, vos autres réponses le sont.");
    expect(setup()).toMatchObject({ keyTyped: false, keyWiped: false, draft: { baseUrl: URL_A } });
    // Ce que le message promet : rouvert, l'assistant retrouve la saisie.
    openDigestSetup();
    expect(setup().draft).toMatchObject({ baseUrl: URL_A, model: "modele", step: 5 });
  });

  it("la fenêtre partie de l'écran sans clé tapée, ou pendant « Activer » : rien à dire", async () => {
    await open();
    await fill();
    setState({ toast: null });
    openModal("switcher");
    digestWindowGone();
    expect(getState().toast).toBeNull();

    openDigestSetup();
    digestKeyEdited(true);
    void saveDigest(KEY);
    openModal("switcher");
    digestWindowGone();
    expect(getState().toast).toBeNull();
    expect(setup()).toMatchObject({ keyTyped: false, keyWiped: false });
  });

  it("la fenêtre partie de l'écran, « à retaper » en cours : il repart de zéro aussi", async () => {
    await open(enabled());
    openDigestSetup();
    digestKeyEdited(true);
    editDigestDraft({ baseUrl: URL_B });
    expect(setup().keyWiped).toBe(true);
    openModal("switcher");
    digestWindowGone();
    expect(setup()).toMatchObject({ keyTyped: false, keyWiped: false });
  });

  it("les réglages partis de l'écran avec un changement ou une clé : c'est dit ; sans rien de changé, non", async () => {
    await open(enabled());
    openDigestSetup();
    setState({ toast: null });
    openModal("switcher");
    digestWindowGone();
    expect(getState().toast).toBeNull();

    for (const change of [() => editDigestDraft({ model: "autre" }), () => digestKeyEdited(true)]) {
      openDigestSetup();
      change();
      setState({ toast: null });
      openModal("switcher");
      digestWindowGone();
      expect(getState().toast).toBe("Les réglages de la Synthèse se sont fermés\u00a0: vos changements n’ont pas été enregistrés.");
    }
    // Ce que le message dit : rouverts, les réglages repartent du moteur.
    openDigestSetup();
    expect(setup().draft.model).toBe("modele");
  });

  it("fermée par l'agent, qui a tranché la question : rien ne lui est redit, et la fermeture suivante n'en hérite pas", async () => {
    await open(enabled());
    openDigestSetup();
    editDigestDraft({ model: "autre" });
    setState({ toast: null });
    closeDigestSetup();
    digestWindowGone();
    expect(getState().modal).toBeNull();
    expect(getState().toast).toBeNull();

    openDigestSetup();
    editDigestDraft({ model: "autre" });
    openModal("switcher");
    digestWindowGone();
    expect(getState().toast).toBe("Les réglages de la Synthèse se sont fermés\u00a0: vos changements n’ont pas été enregistrés.");
  });

  it("ce qui a fermé la fenêtre venait de dire autre chose : les deux messages se lisent", async () => {
    await open();
    await fill();
    digestKeyEdited(true);
    setState({ toast: "releve.txt n’a pas pu être envoyé" });
    setState({ modal: "uncleaned-files", modalRoom: null });
    digestWindowGone();
    expect(getState().toast).toBe(
      "releve.txt n’a pas pu être envoyé L’assistant de la Synthèse s’est fermé\u00a0: la clé tapée n’a pas été gardée, vos autres réponses le sont.",
    );
  });

  it("« Fermer » tranché sans que la fenêtre ait été à l'écran ne fait pas taire la fermeture suivante", async () => {
    await open();
    await fill();
    closeDigestSetup();
    openDigestSetup();
    digestKeyEdited(true);
    setState({ toast: null });
    openModal("switcher");
    digestWindowGone();
    expect(getState().toast).toMatch(/^L’assistant de la Synthèse s’est fermé/);
  });

  // ---- ce que la fenêtre dit perdre suit la règle de sa question de fermeture

  const WIZARD_UNSAVED = "L’assistant de la Synthèse s’est fermé\u00a0: vos changements n’ont pas été enregistrés.";
  const SINCE_CLICK = "Les réglages de la Synthèse se sont fermés\u00a0: ce que vous avez changé depuis le clic n’a pas été pris en compte.";
  const REBUILT = "La fenêtre de la Synthèse a été remise à jour\u00a0: ce que vous y aviez saisi depuis n’a pas été gardé.";

  /** L'assistant resté ouvert après « Activer », sur une saisie faite pendant l'attente. */
  async function wizardKeptOpen() {
    await open();
    await fill();
    digestKeyEdited(true);
    const done = saveDigest(KEY);
    editDigestDraft({ schedule: { kind: "every", hours: 2 } });
    engine.configures[0].resolve(enabled());
    await done;
    expect(getState()).toMatchObject({ modal: "digest", digest: { enabled: true } });
    setState({ toast: null });
  }

  it("l'assistant resté ouvert après « Activer », puis remplacé : le changement non enregistré est dit perdu, sans promettre de le garder", async () => {
    await wizardKeptOpen();
    openModal("about");
    digestWindowGone();
    expect(getState().toast).toBe(WIZARD_UNSAVED);
    // Ce que le message dit : rouverte, la fenêtre est celle des réglages rangés, sans ce changement.
    openDigestSetup();
    expect(setup()).toMatchObject({ kind: "settings", draft: { brief: CONFIG.brief, rooms: CONFIG.scope.kind === "selected" ? CONFIG.scope.rooms : [] } });
    expect(setup().draft.brief).not.toBe(buildBrief(NO_ANSWERS));
  });

  it("l'assistant resté ouvert après « Activer », le changement défait et la clé vidée, puis remplacé : rien à dire ; une clé retapée seule : dit", async () => {
    await wizardKeptOpen();
    editDigestDraft({ ...draftOf(CONFIG), step: 5 });
    digestKeyEdited(false);
    setState({ toast: null });
    openModal("about");
    digestWindowGone();
    expect(getState().toast).toBeNull();

    openDigestSetup();
    digestKeyEdited(true);
    openModal("about");
    digestWindowGone();
    expect(getState().toast).toBe("Les réglages de la Synthèse se sont fermés\u00a0: vos changements n’ont pas été enregistrés.");
  });

  it("fermée pendant « Enregistrer » après une saisie faite depuis le clic : dit ; sans saisie depuis, non", async () => {
    await open(enabled());
    openDigestSetup();
    editDigestDraft({ model: "modele-1" });
    void saveDigest("");
    setState({ toast: null });
    closeModal();
    digestWindowGone();
    expect(getState().toast).toBeNull();

    engine.events?.session({ kind: "loggedOut", error: null });
    for (const since of [() => editDigestDraft({ model: "modele-2" }), () => digestKeyEdited(true)]) {
      await open(enabled());
      openDigestSetup();
      editDigestDraft({ model: "modele-1" });
      void saveDigest("");
      since();
      setState({ toast: null });
      openModal("about");
      digestWindowGone();
      expect(getState().toast).toBe(SINCE_CLICK);
      engine.events?.session({ kind: "loggedOut", error: null });
    }
  });

  it("fermée pendant « Enregistrer » après une saisie faite depuis le clic : l'issue, acceptée ou refusée, ne l'efface pas, les deux se lisent", async () => {
    for (const [settle, outcome] of [
      [() => engine.configures[0].resolve(enabled()), "Réglages de la Synthèse enregistrés."],
      [() => engine.configures[0].reject("base verrouillée."), "Synthèse\u00a0: réglages non enregistrés (base verrouillée.)"],
    ] as const) {
      await open(enabled());
      openDigestSetup();
      const done = saveDigest("");
      editDigestDraft({ model: "modele-2" });
      setState({ toast: null });
      closeModal();
      digestWindowGone();
      expect(getState().toast).toBe(SINCE_CLICK);
      settle();
      await done;
      expect(getState().toast).toBe(`${outcome} ${SINCE_CLICK}`);
      engine.events?.session({ kind: "loggedOut", error: null });
      engine.configures.length = 0;
    }
  });

  it("la perte dite pendant un enregistrement ne se redit pas à l'enregistrement suivant, ni au compte suivant", async () => {
    await open(enabled());
    openDigestSetup();
    const first = saveDigest("");
    editDigestDraft({ model: "modele-2" });
    closeModal();
    digestWindowGone();
    engine.configures[0].resolve(enabled());
    await first;
    openDigestSetup();
    const second = saveDigest("");
    closeModal();
    digestWindowGone();
    engine.configures[1].resolve(enabled());
    await second;
    expect(getState().toast).toBe("Réglages de la Synthèse enregistrés.");

    // Dite, puis la session quittée avant l'issue : le compte suivant ne l'entend pas.
    openDigestSetup();
    void saveDigest("");
    editDigestDraft({ model: "modele-3" });
    closeModal();
    digestWindowGone();
    engine.events?.session({ kind: "loggedOut", error: null });
    await open(enabled());
    openDigestSetup();
    const next = saveDigest("");
    closeModal();
    digestWindowGone();
    engine.configures[engine.configures.length - 1].resolve(enabled());
    await next;
    expect(getState().toast).toBe("Réglages de la Synthèse enregistrés.");
  });

  it("fermée pendant « Désactiver et effacer », quoi qu'on y ait saisi : rien à dire, tout est effacé", async () => {
    await open(enabled());
    openDigestSetup();
    void disableDigest();
    editDigestDraft({ model: "autre" });
    digestKeyEdited(true);
    setState({ toast: null });
    closeModal();
    digestWindowGone();
    expect(getState().toast).toBeNull();
  });

  it("rouverte pendant « Enregistrer », une clé et un réglage tapés entre-temps : acceptée, la fenêtre rebâtie dit l'issue PUIS ce qui s'y perd", async () => {
    await open(enabled());
    openDigestSetup();
    editDigestDraft({ model: "modele-1" });
    const done = saveDigest("");
    closeModal();
    openDigestSetup();
    digestKeyEdited(true);
    editDigestDraft({ model: "modele-2" });
    engine.configures[0].resolve(enabled({ config: { ...CONFIG, service: { ...CONFIG.service, model: "modele-1" } } }));
    await done;
    expect(getState().toast).toBe(`Réglages de la Synthèse enregistrés. ${REBUILT}`);
    expect(setup()).toMatchObject({ keyTyped: false, draft: { model: "modele-1" } });
  });

  it("rouverte pendant « Enregistrer » sans rien y taper : acceptée, seule l'issue est dite", async () => {
    await open(enabled());
    openDigestSetup();
    const done = saveDigest("");
    closeModal();
    openDigestSetup();
    engine.configures[0].resolve(enabled());
    await done;
    expect(getState().toast).toBe("Réglages de la Synthèse enregistrés.");
  });

  it("rouverte pendant « Désactiver et effacer », une clé tapée entre-temps : effacée, la fenêtre rebâtie dit l'issue PUIS ce qui s'y perd", async () => {
    await open(enabled());
    openDigestSetup();
    const done = disableDigest();
    closeModal();
    openDigestSetup();
    digestKeyEdited(true);
    engine.disables[0].resolve(offered());
    await done;
    expect(getState().toast).toBe(`Synthèse désactivée\u00a0: réglages, clé et synthèses effacés. ${REBUILT}`);
  });

  it("l'assistant pas encore activé, rebâti sur place avec une clé tapée : la clé est dite perdue, les réponses gardées", async () => {
    await open();
    await fill();
    digestKeyEdited(true);
    setState({ toast: null });
    openDigestSetup();
    expect(getState().toast).toBe(
      "La fenêtre de la Synthèse a été remise à jour\u00a0: la clé tapée n’a pas été gardée, vos autres réponses le sont.",
    );
    expect(setup().draft).toMatchObject({ baseUrl: URL_A, step: 5 });
    // Ouverte alors qu'elle n'était pas à l'écran : rien n'est rebâti, rien n'est dit.
    closeModal();
    digestKeyEdited(true);
    setState({ toast: null });
    openDigestSetup();
    expect(getState().toast).toBeNull();
  });

  it("le message ne se répète pas : deux fermetures de suite, un autre message affiché avant", async () => {
    await open();
    await fill();
    setState({ toast: "releve.txt n’a pas pu être envoyé" });
    for (let i = 0; i < 2; i++) {
      openDigestSetup();
      digestKeyEdited(true);
      openModal("about");
      digestWindowGone();
    }
    await vi.advanceTimersByTimeAsync(200);
    expect(getState().toast).toBe(
      "releve.txt n’a pas pu être envoyé L’assistant de la Synthèse s’est fermé\u00a0: la clé tapée n’a pas été gardée, vos autres réponses le sont.",
    );
  });

  it("la déconnexion, la question posée par la fenêtre : tout est vidé, et le compte suivant n'hérite pas de la question", async () => {
    await open();
    await fill();
    digestKeyEdited(true);
    setDigestQuestion(() => true);
    engine.events?.session({ kind: "loggedOut", error: null });
    expect(getState()).toMatchObject({ modal: null, digestSetup: null });
    setState({ toast: null });
    digestWindowGone();
    expect(getState().toast).toBeNull();
    engine.initial = offered();
    engine.events?.session({ kind: "ready", userId: "@autre:exemple.org", displayName: "Autre", avatar: null, verified: true });
    await settle();
    openDigestSetup();
    expect(digestAsksBeforeLeaving()).toBe(false);
    engine.events?.menu("about");
    expect(getState().modal).toBe("about");
    expect(setup()).toMatchObject({ keyTyped: false, draft: { baseUrl: "" } });
  });

  // ------------------------------------------------ canaux quittés, état illisible, moteur

  it("un canal quitté sort des canaux cochés à l'ouverture, réglages comme assistant ; sans liste de canaux, rien n'est retiré", async () => {
    await open(enabled({ config: { ...CONFIG, scope: { kind: "selected", rooms: ["a", "parti"] } } }));
    openDigestSetup();
    expect(setup().draft.rooms).toEqual(["a", "parti"]);
    closeModal();
    setState({ channels: [{ id: "a", invited: false }] as never });
    openDigestSetup();
    expect(setup().draft.rooms).toEqual(["a"]);

    engine.events?.digest(offered());
    closeModal();
    openDigestSetup();
    editDigestDraft({ rooms: ["a", "quitte-depuis"] });
    closeModal();
    openDigestSetup();
    expect(setup().draft.rooms).toEqual(["a"]);
  });

  it("la Synthèse illisible pour le moteur : la fenêtre s'ouvre quand même, et « Désactiver et effacer » en sort", async () => {
    engine.unreadable = "synthèses rangées illisibles.";
    await open(enabled());
    expect(getState().digest.available).toBe(false);
    expect(getState().digestUnreadable).toBe("synthèses rangées illisibles.");
    openDigestSetup();
    expect(getState().modal).toBe("digest");

    const done = disableDigest();
    expect(engine.disables).toHaveLength(1);
    engine.disables[0].resolve(offered());
    await done;
    expect(getState().digestUnreadable).toBeNull();
    expect(getState().digest).toEqual(offered());
    expect(getState().modal).toBeNull();
  });

  it("illisible, puis « Réessayer » : relue, la fenêtre repart de l'état du moteur ; encore illisible, elle le redit", async () => {
    engine.unreadable = "synthèses rangées illisibles.";
    await open(enabled());
    openDigestSetup();
    engine.unreadable = "toujours illisibles.";
    retryDigest();
    await settle();
    expect(getState().digestUnreadable).toBe("toujours illisibles.");

    engine.unreadable = null;
    retryDigest();
    await settle();
    expect(getState().digestUnreadable).toBeNull();
    expect(setup().kind).toBe("settings");
    expect(setup().draft.baseUrl).toBe(URL_A);
  });

  it("« Réessayer » qui aboutit, la fenêtre fermée entre-temps : elle ne se rouvre pas", async () => {
    engine.unreadable = "synthèses rangées illisibles.";
    await open(enabled());
    openDigestSetup();
    engine.unreadable = null;
    retryDigest();
    closeModal();
    await settle();
    expect(getState().digestUnreadable).toBeNull();
    expect(getState().modal).toBeNull();
  });

  it("illisible : un état lisible reçu par l'événement lève l'erreur, la déconnexion aussi ; non proposée et lisible, rien ne s'ouvre", async () => {
    engine.unreadable = "synthèses rangées illisibles.";
    await open(enabled());
    engine.events?.digest(enabled());
    expect(getState().digestUnreadable).toBeNull();

    setState({ digestUnreadable: "encore." });
    engine.events?.session({ kind: "loggedOut", error: null });
    expect(getState().digestUnreadable).toBeNull();
    openDigestSetup();
    expect(getState().modal).toBeNull();
  });

  it("l'état du moteur de synthèse illisible à la réouverture : l'ancien état ne vaut plus, sans parler de téléchargement", async () => {
    await open(offered(), ABSENT);
    openDigestSetup();
    await settle();
    closeModal();
    engine.iterionFails = true;
    openDigestSetup();
    await settle();
    expect(getState().digestEngine).toEqual({ state: null, download: null, error: "dossier illisible." });
  });

  it("l'état du moteur de synthèse demandé, puis un téléchargement lancé : ni sa réponse ni son échec tardifs ne touchent au téléchargement", async () => {
    engine.holdIterion = true;
    await open(offered(), ABSENT);
    openDigestSetup();
    await settle();
    void installEngine();
    engine.iterions[0].resolve(INSTALLED);
    await settle();
    expect(getState().digestEngine).toEqual({ state: null, download: { percent: null }, error: null });

    closeModal();
    engine.installs[0].reject("coupé.");
    await settle();
    openDigestSetup();
    await settle();
    void installEngine();
    engine.iterions[1].reject("dossier illisible.");
    await settle();
    expect(getState().digestEngine).toEqual({ state: null, download: { percent: null }, error: null });
  });

  it("un téléchargement qui échoue après la déconnexion ne laisse pas d'erreur au compte suivant", async () => {
    await open(offered(), ABSENT);
    openDigestSetup();
    await settle();
    const done = installEngine();
    engine.events?.session({ kind: "loggedOut", error: null });
    engine.installs[0].reject("coupé.");
    await done;
    expect(getState().digestEngine).toBe(NO_ENGINE);
  });

  it("le refus d'un essai causé par l'heure ne reste pas affiché une fois l'heure corrigée", async () => {
    await open(enabled());
    openDigestSetup();
    editDigestDraft({ schedule: { kind: "daily", at: "" } });
    const done = tryDigest("");
    engine.previews[0].reject("l’heure de la synthèse est illisible.");
    await done;
    expect(setup().trial.kind).toBe("error");
    editDigestDraft({ schedule: { kind: "daily", at: "09:00" } });
    expect(setup().trial).toEqual({ kind: "idle" });
  });

  // ------------------------------------------------ une clé tapée, effacée par un changement d'adresse

  it("une clé tapée, puis l'adresse devenue une autre : la clé est à retaper, même l'adresse revenue à celle de la clé rangée", async () => {
    await open(enabled());
    openDigestSetup();
    digestKeyEdited(true);
    editDigestDraft({ baseUrl: `${URL_A}x` });
    expect(setup()).toMatchObject({ keyTyped: false, keyWiped: true });
    editDigestDraft({ baseUrl: URL_A });
    expect(setup().keyWiped).toBe(true);
    // Le champ vide ne vaut plus « garder la clé rangée » : rien ne part, par aucun des trois envois.
    void saveDigest("");
    void checkDigestService("");
    void tryDigest("");
    await settle();
    expect([engine.configures.length, engine.models.length, engine.previews.length]).toEqual([0, 0, 0]);
    expect(setup()).toMatchObject({ error: KEY_NEEDED, modelsError: KEY_NEEDED, trial: { kind: "error", text: KEY_NEEDED } });
    // Le champ touché sans qu'une clé y reste ne lève rien.
    digestKeyEdited(false);
    expect(setup().keyWiped).toBe(true);
    // Retapée, elle part.
    digestKeyEdited(true);
    expect(setup().keyWiped).toBe(false);
    void saveDigest(KEY);
    expect(engine.configures[0].args).toMatchObject([{ service: { baseUrl: URL_A } }, KEY]);
  });

  it("une clé tapée, puis l'adresse retouchée sous une forme que le moteur range à l'identique : la clé n'est pas à retaper", async () => {
    for (const same of [`${URL_A}/`, "HTTPS://Modeles.Exemple.FR/v1", "https://modeles.exemple.fr:443/v1", ` ${URL_A} `]) {
      await open(enabled());
      openDigestSetup();
      digestKeyEdited(true);
      editDigestDraft({ baseUrl: same });
      expect(setup(), same).toMatchObject({ keyTyped: true, keyWiped: false });
    }
  });

  it("sans clé tapée, changer l'adresse puis y revenir ne demande rien de plus : la clé rangée sert", async () => {
    await open(enabled());
    openDigestSetup();
    editDigestDraft({ baseUrl: URL_B });
    editDigestDraft({ baseUrl: URL_A });
    expect(setup().keyWiped).toBe(false);
    // Une clé tapée puis vidée à la main n'en est plus une.
    digestKeyEdited(true);
    digestKeyEdited(false);
    editDigestDraft({ baseUrl: URL_B });
    editDigestDraft({ baseUrl: URL_A });
    expect(setup().keyWiped).toBe(false);
    void saveDigest("");
    expect(engine.configures[0].args[1]).toBeNull();
  });

  it("une ouverture neuve ne garde pas « à retaper »", async () => {
    await open(enabled());
    openDigestSetup();
    digestKeyEdited(true);
    editDigestDraft({ baseUrl: URL_B });
    closeDigestSetup();
    openDigestSetup();
    expect(setup()).toMatchObject({ keyTyped: false, keyWiped: false });
  });

  // ------------------------------------------------ ce que la fenêtre dit perdre, elle l'a reçu

  const REBUILT_WINDOW = "La fenêtre de la Synthèse a été remise à jour\u00a0: ce que vous y aviez saisi depuis n’a pas été gardé.";
  const SAVED = "Réglages de la Synthèse enregistrés.";

  it("l'issue identique au message encore affiché, puis la perte de la fenêtre rebâtie : les deux se lisent", async () => {
    await open(enabled());
    // Un premier enregistrement vient d'être dit (moins de 6 s).
    setState({ toast: SAVED });
    openDigestSetup();
    editDigestDraft({ model: "modele-1" });
    const done = saveDigest("");
    closeModal();
    digestWindowGone();
    openDigestSetup();
    digestKeyEdited(true);
    editDigestDraft({ model: "modele-2" });
    engine.configures[0].resolve(enabled({ config: { ...CONFIG, service: { ...CONFIG.service, model: "modele-1" } } }));
    await done;
    await vi.advanceTimersByTimeAsync(300);
    expect(getState().toast).toBe(`${SAVED} ${REBUILT_WINDOW}`);
  });

  it("la perte d'un compte, dite pendant son enregistrement, n'est pas redite au compte suivant même si son enregistrement à lui part avant", async () => {
    await open(enabled());
    openDigestSetup();
    void saveDigest("");
    editDigestDraft({ model: "modele-A" });
    closeModal();
    digestWindowGone();
    expect(getState().toast).toMatch(/depuis le clic/);
    engine.events?.session({ kind: "loggedOut", error: null });
    setState({ toast: null });
    await open(enabled());
    openDigestSetup();
    const next = saveDigest("");
    engine.configures[engine.configures.length - 1].resolve(enabled());
    await next;
    expect(getState().toast).toBe(SAVED);
  });

  it("« Enregistrer » accepté fenêtre ouverte (saisie pendant l'attente), puis « Désactiver et effacer » fermé : rien n'est dit perdu", async () => {
    await open(enabled());
    openDigestSetup();
    editDigestDraft({ model: "modele-1" });
    const done = saveDigest("");
    editDigestDraft({ model: "modele-2" });
    engine.configures[0].resolve(enabled({ config: { ...CONFIG, service: { ...CONFIG.service, model: "modele-1" } } }));
    await done;
    expect(setup().notice).toMatch(/tels qu’ils étaient au clic/);
    void disableDigest();
    setState({ toast: null });
    closeModal();
    digestWindowGone();
    expect(getState().toast).toBeNull();
  });

  it("un enregistrement du compte A en vol, compte B : « Désactiver et effacer » fermé : rien n'est dit perdu", async () => {
    await open(enabled());
    openDigestSetup();
    editDigestDraft({ model: "modele-A" });
    void saveDigest("");
    engine.events?.session({ kind: "loggedOut", error: null });
    await open(enabled());
    openDigestSetup();
    void disableDigest();
    setState({ toast: null });
    closeModal();
    digestWindowGone();
    expect(getState().toast).toBeNull();
  });

  it("un enregistrement du compte A en vol, compte B : son assistant remplacé, une clé tapée, dit la clé perdue, pas « depuis le clic »", async () => {
    await open(enabled());
    openDigestSetup();
    editDigestDraft({ model: "modele-A" });
    void saveDigest("");
    engine.events?.session({ kind: "loggedOut", error: null });
    await open();
    await fill();
    digestKeyEdited(true);
    setState({ toast: null });
    openModal("about");
    digestWindowGone();
    expect(getState().toast).toBe("L’assistant de la Synthèse s’est fermé\u00a0: la clé tapée n’a pas été gardée, vos autres réponses le sont.");
  });

  it("enregistré fenêtre ouverte, puis le réglage remis à sa valeur d'ouverture pendant l'attente : remplacée, ce changement est dit perdu", async () => {
    await open(enabled());
    openDigestSetup();
    editDigestDraft({ model: "modele-1" });
    const done = saveDigest("");
    editDigestDraft({ model: "modele" });
    engine.configures[0].resolve(enabled({ config: { ...CONFIG, service: { ...CONFIG.service, model: "modele-1" } } }));
    await done;
    expect(setup().notice).not.toBeNull();
    setState({ toast: null });
    openModal("about");
    digestWindowGone();
    expect(getState().toast).toBe("Les réglages de la Synthèse se sont fermés\u00a0: vos changements n’ont pas été enregistrés.");
  });

  it("l'assistant rouvert pendant « Activer » sans rien y changer, puis remplacé : rien n'est dit ; une réponse changée seule, ou la clé retapée seule : dit", async () => {
    for (const [change, said] of [
      [() => {}, null],
      [() => editDigestDraft({ answers: { ...NO_ANSWERS, role: "Juriste" } }), "L’assistant de la Synthèse s’est fermé\u00a0: ce que vous avez changé depuis le clic n’a pas été pris en compte."],
      [() => digestKeyEdited(true), "L’assistant de la Synthèse s’est fermé\u00a0: ce que vous avez changé depuis le clic n’a pas été pris en compte."],
    ] as const) {
      await open();
      await fill();
      digestKeyEdited(true);
      void saveDigest(KEY);
      closeModal();
      digestWindowGone();
      openDigestSetup();
      change();
      setState({ toast: null });
      openModal("about");
      digestWindowGone();
      expect(getState().toast).toBe(said);
      engine.events?.session({ kind: "loggedOut", error: null });
      engine.configures.length = 0;
    }
  });
});
