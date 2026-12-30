// Assistant et réglages de la Synthèse (#1023), côté magasin : la saisie gardée à la fermeture,
// aucune clé dans aucune demande (elle se saisit dans la fenêtre de confirmation du moteur), la
// clé confirmée attendue avant « Vérifier », « Essayer » et « Synthèse activée. », les canaux
// d'après le moteur, le refus du moteur montré, la réponse tardive qui n'agit ni sur une fenêtre
// fermée ni sur un autre compte, le moteur de synthèse et son téléchargement, et tout vidé à la
// déconnexion. Un faux moteur répond quand l'essai le décide.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { DIGEST_STOPPED, digestStatus, NO_CONFIRMED_KEY, NO_DIGEST } from "./digest";
import { buildBrief, NO_ANSWERS } from "./digest-brief";
import { draftChanged, draftFromConfig, draftModel, NO_ENGINE } from "./digest-setup";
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
  // Chaque demande garde TOUS ses arguments : une clé ajoutée en second se verrait.
  models: [] as Pending<unknown[]>[],
  previews: [] as Pending<unknown[]>[],
  configures: [] as Pending<unknown[]>[],
  disables: [] as Pending<[]>[],
  requestKeys: [] as Pending<unknown[]>[],
  includes: [] as Pending<unknown[]>[],
  dismisses: [] as Pending<unknown[]>[],
  runs: [] as Pending<unknown[]>[],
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
          digestRequestKey: held(engine.requestKeys),
          digestRoomInclude: held(engine.includes),
          digestRoomDismiss: held(engine.dismisses),
          digestRunNow: held(engine.runs),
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
  chooseDigestModel,
  closeDigestSetup,
  closeModal,
  DIGEST_KEY_WINDOW,
  digestRoomChoice,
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
  requestDigestKey,
  retryDigest,
  runDigest,
  saveDigest,
  setDigestQuestion,
  setState,
  showDigestRooms,
  tryDigest,
} = await import("./store");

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
/** Les salons rejoints, tels que le moteur les juge : « a » et « b » se lisent. */
const JOINED: DigestState["joinedRooms"] = [
  { roomId: "a", exclusion: null },
  { roomId: "b", exclusion: null },
];
/** Le compte de la session : le moteur laisse un état d’un autre compte. */
const ME = "@moi:exemple.org";
/** La Synthèse proposée, pas encore activée. */
const offered = (): DigestState => ({ ...NO_DIGEST, userId: ME, available: true, joinedRooms: JOINED });
/** La Synthèse activée, sa clé confirmée pour `URL_A`. */
const enabled = (over: Partial<DigestState> = {}): DigestState => ({
  ...NO_DIGEST,
  userId: ME,
  available: true,
  enabled: true,
  hasKey: true,
  config: CONFIG,
  joinedRooms: JOINED,
  ...over,
});
/** Activée, la clé pas encore confirmée : l'adresse attend la fenêtre de confirmation. */
const waiting = (over: Partial<DigestState> = {}): DigestState => enabled({ hasKey: false, pendingAddress: URL_A, ...over });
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

/** Le modèle que la fenêtre montre : le saisi, sinon celui rangé pour cette adresse. */
const model = () => draftModel(setup().draft, getState().digest.config);
/** La réponse du moteur à « Vérifier » : ces modèles, dont le service ne dit rien. */
const offer = (...ids: unknown[]) => ({ models: ids.map((id) => ({ id, tools: null })), suggested: null as string | null });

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
    for (const list of [
      engine.models,
      engine.previews,
      engine.configures,
      engine.disables,
      engine.installs,
      engine.requestKeys,
      engine.includes,
      engine.dismisses,
      engine.runs,
    ])
      list.length = 0;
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
    expect(setup().draft).toMatchObject({ step: 0, consent: false, baseUrl: "", model: null, brief: buildBrief(NO_ANSWERS) });
    await settle();
    expect(getState().digestEngine).toEqual({ state: ABSENT, download: null, error: null });
  });

  it("activée : les réglages, partis de ce que le moteur garde", async () => {
    await open(enabled());
    openDigestSetup();
    expect(setup().kind).toBe("settings");
    expect(setup().draft).toMatchObject({ baseUrl: URL_A, model: null, rooms: ["a"], brief: "Ma consigne.", schedule: { kind: "every", hours: 2 } });
    expect(model()).toBe("modele");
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
    expect(model()).toBe("modele");
  });

  // ------------------------------------------------------------------ la clé, hors de la page

  it("aucune demande ne porte de clé : « Vérifier », « Essayer », « Enregistrer » et « Saisir la clé… » partent sans elle", async () => {
    await open(enabled());
    openDigestSetup();
    void checkDigestService();
    void tryDigest();
    void saveDigest();
    void requestDigestKey();
    expect(engine.models.map((call) => call.args)).toEqual([[URL_A, "modele"]]);
    expect(engine.previews.map((call) => call.args.length)).toEqual([1]);
    expect(engine.configures.map((call) => call.args.length)).toEqual([1]);
    expect(engine.requestKeys.map((call) => call.args)).toEqual([[]]);
    expect(engine.previews[0].args[0]).toMatchObject({ service: { baseUrl: URL_A, model: "modele", effort: "high" } });
  });

  it("« Vérifier » et « Essayer » attendent la clé confirmée de l'adresse des réglages : sinon, rien ne part", async () => {
    const blocked: [string, DigestState, string][] = [
      ["l'assistant, pas encore activé", offered(), URL_A],
      ["activée, aucune clé confirmée", enabled({ hasKey: false }), URL_A],
      ["l'adresse en attente de la fenêtre", waiting(), URL_A],
      ["une autre adresse que celle des réglages", enabled(), URL_B],
    ];
    for (const [what, initial, baseUrl] of blocked) {
      await open(initial);
      await fill();
      editDigestDraft({ baseUrl });
      await checkDigestService();
      await tryDigest();
      expect([engine.models.length, engine.previews.length], what).toEqual([0, 0]);
      expect(setup(), what).toMatchObject({ checking: false, trial: { kind: "idle" } });
      engine.events?.session({ kind: "loggedOut", error: null });
    }
    // Le témoin : la clé confirmée, la même adresse sous une autre forme, les deux partent.
    await open(enabled());
    openDigestSetup();
    editDigestDraft({ baseUrl: `${URL_A}/` });
    void checkDigestService();
    void tryDigest();
    expect([engine.models.length, engine.previews.length]).toEqual([1, 1]);
  });

  // ------------------------------------------------ première activation : la clé attend la fenêtre

  it("« Activer » accepté sans clé confirmée : rien n'annonce « Synthèse activée. » ; les réglages prennent la place et disent la fenêtre ; la clé confirmée, elle est annoncée et la vue s'ouvre", async () => {
    await open();
    await fill();
    const done = saveDigest();
    engine.configures[0].resolve(waiting());
    await done;
    expect(getState().toast).toBeNull();
    expect(getState().spoken).toBe(`Synthèse enregistrée. ${DIGEST_KEY_WINDOW}`);
    expect(getState()).toMatchObject({ modal: "digest", view: "channel", digest: { enabled: true, hasKey: false, pendingAddress: URL_A } });
    expect(setup()).toMatchObject({ kind: "settings", saving: false, draft: { baseUrl: URL_A } });

    // La fenêtre refusée : toujours pas de clé, toujours rien d'annoncé.
    engine.events?.digest(enabled({ hasKey: false }));
    expect(getState().spoken).not.toBe("Synthèse activée.");
    expect(getState().modal).toBe("digest");

    engine.events?.digest(enabled());
    expect(getState().spoken).toBe("Synthèse activée.");
    expect(getState()).toMatchObject({ modal: null, view: "digest", digestSetup: null });
    expect(getState().toast).toBeNull();

    // Une seule fois : l'état suivant n'annonce plus rien.
    setState({ spoken: null });
    engine.events?.digest(enabled({ seen: 3 }));
    await vi.advanceTimersByTimeAsync(200);
    expect(getState()).toMatchObject({ spoken: null, toast: null });
  });

  it("la clé confirmée, les réglages ouverts avec une saisie changée : « Synthèse activée. » est dit, la fenêtre reste", async () => {
    await open();
    await fill();
    const done = saveDigest();
    engine.configures[0].resolve(waiting());
    await done;
    editDigestDraft({ model: "autre" });
    engine.events?.digest(enabled());
    expect(getState().toast).toBe("Synthèse activée. Ce que vous avez changé dans les réglages n’est pas encore enregistré.");
    expect(getState()).toMatchObject({ modal: "digest", view: "channel" });
    expect(setup().draft.model).toBe("autre");
  });

  // ------------------------------------------------------------------ le modèle (#1670)

  const TO_CHOOSE = "Aucun modèle n’est choisi\u00a0: choisissez-en un dans les réglages de la Synthèse. Rien ne s’écrit avant.";
  /** Les réglages rangés, avec ce modèle ; vide : aucun n'est encore choisi. */
  const using = (name: string): DigestConfig => ({ ...CONFIG, service: { ...CONFIG.service, model: name } });
  /** L'assistant rempli sans parler de modèle, « Activer » accepté : la clé attend sa fenêtre. */
  async function activate() {
    await open();
    openDigestSetup();
    await settle();
    editDigestDraft({ consent: true, baseUrl: URL_A, rooms: ["a"], step: 5 });
    const done = saveDigest();
    expect((engine.configures[0].args[0] as DigestConfig).service.model).toBe("");
    engine.configures[0].resolve(waiting({ config: using("") }));
    await done;
  }

  it("l'assistant ne demande pas de modèle ; celui que le moteur choisit avec la clé est montré, et ne compte pas comme une saisie", async () => {
    await activate();
    expect(setup().kind).toBe("settings");
    expect(model()).toBe("");
    engine.events?.digest(enabled({ config: using("deepseek-v4") }));
    // Rien n'a été saisi : la fenêtre se ferme, comme avec un modèle saisi dans l'assistant.
    expect(getState().spoken).toBe("Synthèse activée.");
    expect(getState()).toMatchObject({ modal: null, view: "digest", digestSetup: null, toast: null });
    expect(engine.models).toHaveLength(0);
  });

  it("la clé confirmée, une autre saisie en cours : le modèle choisi par le moteur part avec elle, il n'est pas effacé", async () => {
    await activate();
    editDigestDraft({ brief: "Autre consigne." });
    engine.events?.digest(enabled({ config: using("deepseek-v4") }));
    expect(getState().modal).toBe("digest");
    expect(model()).toBe("deepseek-v4");
    void saveDigest();
    expect(engine.configures[1].args[0]).toMatchObject({ brief: "Autre consigne.", service: { model: "deepseek-v4" } });
  });

  it("la clé confirmée sans modèle : les réglages restent, disent de le choisir et demandent la liste ; « Synthèse activée. » n'est pas dit", async () => {
    await activate();
    engine.events?.digest(enabled({ config: using("") }));
    expect(getState()).toMatchObject({ modal: "digest", view: "channel", toast: null });
    expect(getState().spoken).not.toBe("Synthèse activée.");
    expect(setup()).toMatchObject({ kind: "settings", notice: TO_CHOOSE, checking: true });
    expect(engine.models.map((call) => call.args)).toEqual([[URL_A, ""]]);
    // Dit une fois : l'état suivant ne redemande rien, et n'efface pas ce que l'agent tape.
    editDigestDraft({ model: "mist" });
    engine.events?.digest(enabled({ config: using(""), seen: 3 }));
    expect(engine.models).toHaveLength(1);
    expect(setup()).toMatchObject({ notice: null, draft: { model: "mist" } });
  });

  it("la clé confirmée sans modèle, réglages fermés : un message le dit, rien n'est demandé au service", async () => {
    await activate();
    closeModal();
    digestWindowGone();
    engine.events?.digest(enabled({ config: using("") }));
    expect(getState().toast).toBe(TO_CHOOSE);
    expect(getState().modal).toBeNull();
    expect(engine.models).toHaveLength(0);
  });

  it("un état reçu entre la clé et le modèle : le manque est dit, puis « Synthèse activée. » quand le modèle arrive, une fois", async () => {
    await activate();
    engine.events?.digest(enabled({ config: using("") }));
    expect(setup().notice).toBe(TO_CHOOSE);
    expect(getState().spoken).not.toBe("Synthèse activée.");
    engine.events?.digest(enabled({ config: using("deepseek-v4") }));
    // Rien n'a été saisi : comme sans cet état, la vue prend la place des réglages.
    expect(getState().spoken).toBe("Synthèse activée.");
    expect(getState()).toMatchObject({ modal: null, view: "digest", digestSetup: null, toast: null });
    setState({ spoken: null });
    engine.events?.digest(enabled({ config: using("deepseek-v4"), seen: 3 }));
    await vi.advanceTimersByTimeAsync(200);
    expect(getState()).toMatchObject({ spoken: null, toast: null });
  });

  it("un état reçu entre la clé et le modèle, réglages fermés : « Synthèse activée. » remplace le manque", async () => {
    await activate();
    closeModal();
    digestWindowGone();
    engine.events?.digest(enabled({ config: using("") }));
    expect(getState().toast).toBe(TO_CHOOSE);
    engine.events?.digest(enabled({ config: using("deepseek-v4") }));
    await vi.advanceTimersByTimeAsync(200);
    expect(getState().toast).toBe("Synthèse activée.");
  });

  it("un état reçu entre la clé et le modèle, un autre modèle saisi depuis : l'activation est dite, et qu'il reste à enregistrer", async () => {
    await activate();
    engine.events?.digest(enabled({ config: using("") }));
    editDigestDraft({ model: "mistral-large" });
    engine.events?.digest(enabled({ config: using("deepseek-v4") }));
    expect(getState().toast).toBe("Synthèse activée. Ce que vous avez changé dans les réglages n’est pas encore enregistré.");
    expect(getState()).toMatchObject({ modal: "digest", view: "channel" });
    expect(model()).toBe("mistral-large");
  });

  it("le modèle manquant dit seul ou à la suite d'un enregistrement : le message part quand le modèle arrive", async () => {
    await open(enabled({ config: using("") }));
    closeModal();
    for (const said of [TO_CHOOSE, `Réglages de la Synthèse enregistrés. ${TO_CHOOSE}`]) {
      engine.events?.digest(enabled({ config: using("") }));
      setState({ toast: said });
      engine.events?.digest(enabled({ config: using("deepseek-v4") }));
      expect(getState().toast, said).toBeNull();
    }
    // Un autre message ne part pas.
    engine.events?.digest(enabled({ config: using("") }));
    setState({ toast: "Message envoyé." });
    engine.events?.digest(enabled({ config: using("deepseek-v4") }));
    expect(getState().toast).toBe("Message envoyé.");
  });

  it("le modèle manquant ne cache pas ce qui reste à enregistrer", async () => {
    const kept = { config: using(""), pendingAddress: URL_A, hasKey: false };
    await open(enabled(kept));
    openDigestSetup();
    editDigestDraft({ brief: "Autre consigne." });
    const done = saveDigest();
    editDigestDraft({ brief: "Encore une autre." });
    engine.configures[0].resolve(enabled(kept));
    await done;
    const unsaved = setup().notice;
    expect(unsaved).toMatch(/enregistrez de nouveau\.$/);
    engine.events?.digest(enabled({ config: using("") }));
    expect(setup().notice).toBe(`${TO_CHOOSE} ${unsaved}`);
    engine.events?.digest(enabled({ config: using("deepseek-v4") }));
    expect(setup().notice).toBe(unsaved);
  });

  it("une autre clé confirmée, toujours sans modèle : ce que la clé d'avant a rendu s'efface, le manque est redit, la liste redemandée", async () => {
    await activate();
    engine.events?.digest(enabled({ config: using("") }));
    engine.models[0].reject(new Error("le service a refusé la clé (401)."));
    await settle();
    expect(setup().modelsError).toBe("le service a refusé la clé (401).");
    // « Changer la clé… » : la fenêtre s'ouvre, puis l'autre clé est confirmée.
    engine.events?.digest(enabled({ config: using(""), pendingAddress: URL_A }));
    editDigestDraft({ brief: "Autre consigne." });
    expect(setup().notice).toBeNull();
    engine.events?.digest(enabled({ config: using("") }));
    expect(setup()).toMatchObject({ modelsError: null, notice: TO_CHOOSE, checking: true });
    expect(engine.models).toHaveLength(2);
  });

  it("une autre clé confirmée : la réponse tardive obtenue avec la clé d'avant est laissée", async () => {
    await activate();
    engine.events?.digest(enabled({ config: using("") }));
    engine.events?.digest(enabled({ config: using(""), pendingAddress: URL_A }));
    editDigestDraft({ brief: "Autre consigne." });
    engine.events?.digest(enabled({ config: using("deepseek-v4") }));
    engine.models[0].reject(new Error("le service a refusé la clé (401)."));
    await settle();
    expect(setup()).toMatchObject({ modelsError: null, checking: false });
    expect(model()).toBe("deepseek-v4");
    expect(engine.models).toHaveLength(1);
  });

  it("enregistré sans modèle, une clé attendant sa fenêtre : rien n'est dit du modèle avant la décision", async () => {
    await open(enabled({ config: using(""), pendingAddress: URL_A }));
    openDigestSetup();
    editDigestDraft({ brief: "Autre consigne." });
    const done = saveDigest();
    expect(engine.configures[0].args[0]).toMatchObject({ service: { model: "" } });
    engine.configures[0].resolve(enabled({ config: using(""), pendingAddress: URL_A }));
    await done;
    expect(getState().toast).toBe(`Réglages de la Synthèse enregistrés. ${DIGEST_KEY_WINDOW}`);
    expect(engine.models).toHaveLength(0);
    engine.events?.digest(enabled({ config: using("") }));
    await vi.advanceTimersByTimeAsync(200);
    expect(getState().toast).toBe(TO_CHOOSE);
  });

  it("un modèle tapé puis effacé avant la clé : le moteur le choisira, et son choix est montré", async () => {
    await activate();
    editDigestDraft({ model: "m" });
    editDigestDraft({ model: "" });
    expect(setup().draft.model).toBeNull();
    engine.events?.digest(enabled({ config: using("deepseek-v4") }));
    // Rien n'est saisi : la fenêtre se ferme, comme si le champ n'avait pas été touché.
    expect(getState()).toMatchObject({ modal: null, view: "digest" });
  });

  it("un modèle rangé, puis effacé : le champ reste vide, clé confirmée ou en attente", async () => {
    for (const pendingAddress of [null, URL_A]) {
      await open(enabled({ pendingAddress }));
      openDigestSetup();
      editDigestDraft({ model: "" });
      expect(setup().draft.model).toBe("");
    }
  });

  it("un modèle pris dans la liste d'une adresse ne part pas vers une autre ; un nom tapé hors de la liste reste", async () => {
    for (const [name, kept] of [["deepseek-v4", null], ["mon-modele", "mon-modele"]] as const) {
      await open(enabled({ config: using("deepseek-v3.2") }));
      openDigestSetup();
      const check = checkDigestService();
      engine.models[engine.models.length - 1].resolve(offer("deepseek-v3.2", "deepseek-v4"));
      await check;
      editDigestDraft({ model: name });
      editDigestDraft({ baseUrl: URL_B });
      expect(setup().draft.model).toBe(kept);
      expect(model()).toBe(kept ?? "");
    }
  });

  it("au lancement, un modèle qui manque depuis avant : la vue le dit, aucun message ne le répète", async () => {
    await open(enabled({ config: using("") }));
    expect(digestStatus(getState().digest, null)).toMatchObject({ error: true, needsModel: true });
    expect(getState().toast).toBeNull();
  });

  it("« Choisir un modèle… » : les réglages, et la liste du service demandée aussitôt", async () => {
    await open(enabled({ config: using("") }));
    chooseDigestModel();
    expect(getState().modal).toBe("digest");
    expect(setup()).toMatchObject({ kind: "settings", checking: true });
    expect(engine.models.map((call) => call.args)).toEqual([[URL_A, ""]]);
  });

  it("de retour à l'adresse déjà confirmée, son modèle reste à choisir : la fenêtre reste, le dit et demande la liste", async () => {
    // L'adresse rangée est la seconde, encore à confirmer ; le moteur garde la clé de la première.
    const second: DigestConfig = { ...CONFIG, service: { ...CONFIG.service, baseUrl: URL_B } };
    await open(enabled({ config: second, hasKey: false, pendingAddress: URL_B }));
    openDigestSetup();
    editDigestDraft({ baseUrl: URL_A });
    const done = saveDigest();
    expect(engine.configures[0].args[0]).toMatchObject({ service: { baseUrl: URL_A, model: "" } });
    engine.configures[0].resolve(enabled({ config: using("") }));
    await done;
    expect(getState()).toMatchObject({ modal: "digest", toast: null });
    expect(setup()).toMatchObject({ kind: "settings", saving: false, notice: TO_CHOOSE, checking: true, draft: { baseUrl: URL_A } });
    expect(engine.models.map((call) => call.args)).toEqual([[URL_A, ""]]);
  });

  it("de retour à l'adresse déjà confirmée, un modèle choisi entre la demande et sa réponse : l'état le plus récent compte", async () => {
    const second: DigestConfig = { ...CONFIG, service: { ...CONFIG.service, baseUrl: URL_B } };
    await open(enabled({ config: second, hasKey: false, pendingAddress: URL_B }));
    openDigestSetup();
    editDigestDraft({ baseUrl: URL_A });
    const done = saveDigest();
    engine.events?.digest(enabled({ config: using("deepseek-v4") }));
    engine.configures[0].resolve(enabled({ config: using("") }));
    await done;
    expect(getState().modal).toBeNull();
    expect(getState().toast).toBe("Réglages de la Synthèse enregistrés.");
  });

  it("de retour à l'adresse déjà confirmée, la fenêtre fermée avant la réponse : le message dit l'issue, puis le modèle à choisir", async () => {
    const second: DigestConfig = { ...CONFIG, service: { ...CONFIG.service, baseUrl: URL_B } };
    await open(enabled({ config: second, hasKey: false, pendingAddress: URL_B }));
    openDigestSetup();
    editDigestDraft({ baseUrl: URL_A });
    const done = saveDigest();
    closeModal();
    digestWindowGone();
    engine.configures[0].resolve(enabled({ config: using("") }));
    await done;
    expect(getState().toast).toBe(`Réglages de la Synthèse enregistrés. ${TO_CHOOSE}`);
    expect(getState().modal).toBeNull();
  });

  it("« Vérifier » dit au moteur le modèle montré ; celui qu'il conseille est annoncé, jamais pris d'office", async () => {
    await open(enabled({ config: using("deepseek-v3.2") }));
    openDigestSetup();
    const first = checkDigestService();
    expect(engine.models[0].args).toEqual([URL_A, "deepseek-v3.2"]);
    engine.models[0].resolve({ ...offer("deepseek-v3.2", "deepseek-v4"), suggested: "deepseek-v4" });
    await first;
    expect(setup().models?.suggested).toBe("deepseek-v4");
    expect(getState().spoken).toBe("Service vérifié\u00a0: 2 modèles proposés. Le modèle DeepSeek le plus récent de ce service\u00a0: deepseek-v4.");
    expect(model()).toBe("deepseek-v3.2");
    // Un nom tapé, pas encore enregistré, est celui qui compte.
    editDigestDraft({ model: " autre " });
    void checkDigestService();
    expect(engine.models[1].args).toEqual([URL_A, "autre"]);
  });

  it("« Essayer » attend un modèle : rien ne part sans lui", async () => {
    await open(enabled({ config: using("") }));
    openDigestSetup();
    await tryDigest();
    expect(engine.previews).toHaveLength(0);
    editDigestDraft({ model: "m1" });
    void tryDigest();
    expect(engine.previews[0].args[0]).toMatchObject({ service: { model: "m1" } });
  });

  it("le modèle vidé, puis la fenêtre remplacée : c'est un changement, et sa perte est dite", async () => {
    await open(enabled());
    openDigestSetup();
    editDigestDraft({ model: "" });
    setState({ toast: null });
    openModal("switcher");
    digestWindowGone();
    expect(getState().toast).toBe("Les réglages de la Synthèse se sont fermés\u00a0: vos changements n’ont pas été enregistrés.");
  });

  it("la clé confirmée après la fermeture des réglages : « Synthèse activée. » est dit, rien ne s'ouvre", async () => {
    await open();
    await fill();
    const done = saveDigest();
    engine.configures[0].resolve(waiting());
    await done;
    closeModal();
    engine.events?.digest(enabled());
    expect(getState().toast).toBe("Synthèse activée.");
    expect(getState()).toMatchObject({ modal: null, view: "channel" });
  });

  it("désactivée pendant l'attente de la clé : l'attente est oubliée, une clé confirmée plus tard n'annonce rien", async () => {
    await open();
    await fill();
    const done = saveDigest();
    engine.configures[0].resolve(waiting());
    await done;
    engine.events?.digest(offered());
    setState({ spoken: null, toast: null });
    engine.events?.digest(enabled());
    expect(getState().spoken).toBeNull();
    expect(getState().toast).toBeNull();
    expect(getState().view).toBe("channel");
  });

  it("fermé pendant « Activer », accepté sans clé : le message dit la fenêtre, pas « Synthèse activée. » ; la clé confirmée, il le dit", async () => {
    await open();
    await fill();
    const done = saveDigest();
    closeModal();
    engine.configures[0].resolve(waiting());
    await done;
    expect(getState().toast).toBe(`Synthèse enregistrée. ${DIGEST_KEY_WINDOW}`);
    engine.events?.digest(enabled());
    await vi.advanceTimersByTimeAsync(200);
    expect(getState().toast).toBe("Synthèse activée.");
  });

  it("« Enregistrer » vers une nouvelle adresse : le message dit la fenêtre de confirmation", async () => {
    await open(enabled());
    openDigestSetup();
    editDigestDraft({ baseUrl: URL_B });
    const done = saveDigest();
    engine.configures[0].resolve(enabled({ hasKey: false, pendingAddress: URL_B, config: { ...CONFIG, service: { ...CONFIG.service, baseUrl: URL_B } } }));
    await done;
    expect(getState().modal).toBeNull();
    expect(getState().toast).toBe(`Réglages de la Synthèse enregistrés. ${DIGEST_KEY_WINDOW}`);
  });

  // ------------------------------------------------ « Saisir la clé… »

  it("« Saisir la clé… » : le moteur ouvre la fenêtre, son état entre en mémoire ; son refus reste dans la fenêtre, ou est dit", async () => {
    await open(enabled({ hasKey: false }));
    openDigestSetup();
    const asked = requestDigestKey();
    expect(setup().requesting).toBe(true);
    void requestDigestKey();
    expect(engine.requestKeys).toHaveLength(1);
    engine.requestKeys[0].resolve(waiting());
    await asked;
    expect(getState().digest.pendingAddress).toBe(URL_A);
    expect(setup()).toMatchObject({ requesting: false, requestError: null });
    expect(getState().spoken).toBe(DIGEST_KEY_WINDOW);

    const refused = requestDigestKey();
    engine.requestKeys[1].reject("fenêtre de confirmation de l'adresse non ouverte");
    await refused;
    expect(setup()).toMatchObject({ requesting: false, requestError: "fenêtre de confirmation de l'adresse non ouverte" });
    expect(getState().toast).toBeNull();

    closeModal();
    const late = requestDigestKey();
    engine.requestKeys[2].reject("pas activée.");
    await late;
    expect(getState().toast).toBe("Synthèse\u00a0: la fenêtre de confirmation ne s’est pas ouverte (pas activée.)");
  });

  it("« Saisir la clé… » depuis la vue, après une demande finie fenêtre fermée : la nouvelle demande part", async () => {
    await open(enabled({ hasKey: false }));
    openDigestSetup();
    const first = requestDigestKey();
    closeModal();
    engine.requestKeys[0].resolve(waiting());
    await first;
    void requestDigestKey();
    expect(engine.requestKeys).toHaveLength(2);
  });

  // ------------------------------------------------ « Tous » : les listes du moteur

  it("« Tous » au passage : les canaux montrés, à l'enregistrement comme à l'essai ; déjà rangé, le scope du moteur tel quel", async () => {
    await open(enabled());
    const team = { invited: false, kind: "team", teamIds: [], name: "x" };
    setState({ channels: [{ ...team, id: "b" }, { ...team, id: "a" }, { ...team, id: "hors-moteur" }] as never });
    openDigestSetup();
    editDigestDraft({ scope: "all" });
    void tryDigest();
    void saveDigest();
    // Ceux que la fenêtre montre : la barre latérale, filtrée par le moteur, triée comme il range.
    expect((engine.previews[0].args[0] as DigestConfig).scope).toEqual({ kind: "all", rooms: ["a", "b"] });
    expect((engine.configures[0].args[0] as DigestConfig).scope).toEqual({ kind: "all", rooms: ["a", "b"] });
    engine.events?.session({ kind: "loggedOut", error: null });

    const all: DigestConfig["scope"] = { kind: "all", rooms: ["a"], dismissed: ["c"] };
    await open(enabled({ config: { ...CONFIG, scope: all }, pendingRooms: ["b"] }));
    openDigestSetup();
    expect(setup().draft.scope).toBe("all");
    void tryDigest();
    void saveDigest();
    expect((engine.previews[1].args[0] as DigestConfig).scope).toEqual(all);
    expect((engine.configures[1].args[0] as DigestConfig).scope).toEqual(all);
  });

  it("« Tous » au passage sans canal montré : ni l'essai ni l'enregistrement ne partent, la fenêtre dit pourquoi", async () => {
    await open(enabled());
    setState({ channels: [] });
    openDigestSetup();
    editDigestDraft({ scope: "all" });
    expect(setup().draft.allRooms).toEqual([]);
    void tryDigest();
    void saveDigest();
    expect(engine.previews).toHaveLength(0);
    expect(engine.configures).toHaveLength(0);
    expect(setup().trial).toEqual({ kind: "error", text: "Aucun canal ne peut être lu pour l’instant." });
    expect(setup().error).toBe("Aucun canal ne peut être lu pour l’instant.");
  });

  it("« Tous » au passage : la fenêtre tient la liste à jour sans effacer ce qu'elle dit ; l'essai, lui, ne vaut plus", async () => {
    await open(enabled());
    const team = { invited: false, kind: "team", teamIds: [], name: "x" };
    setState({ channels: [{ ...team, id: "a" }] as never });
    openDigestSetup();
    editDigestDraft({ scope: "all" });
    setState({ digestSetup: { ...setup(), error: "refus montré", trial: { kind: "empty" } } });
    showDigestRooms(["a", "b"]);
    expect(setup().draft.allRooms).toEqual(["a", "b"]);
    expect(setup().error).toBe("refus montré");
    expect(setup().trial).toEqual({ kind: "idle" });
    // La même liste : rien ne bouge.
    setState({ digestSetup: { ...setup(), trial: { kind: "empty" } } });
    showDigestRooms(["a", "b"]);
    expect(setup().trial).toEqual({ kind: "empty" });
  });

  it("« Ajouter » et « Écarter » : le moteur range le choix, son état entre en mémoire ; son refus est rendu à la fenêtre, ou dit", async () => {
    const all: DigestConfig["scope"] = { kind: "all", rooms: ["a"], dismissed: [] };
    await open(enabled({ config: { ...CONFIG, scope: all }, pendingRooms: ["b"] }));
    openDigestSetup();
    const added = digestRoomChoice("b", true);
    expect(engine.includes.map((call) => call.args)).toEqual([["b"]]);
    const included = enabled({ config: { ...CONFIG, scope: { kind: "all", rooms: ["a", "b"], dismissed: [] } } });
    engine.includes[0].resolve(included);
    expect(await added).toEqual({ kind: "accepted" });
    expect(getState().digest).toEqual(included);
    // Rangé par le moteur : la fenêtre ouverte n'a rien de changé à perdre.
    setState({ toast: null });

    const dismissed = digestRoomChoice("a", false);
    expect(engine.dismisses.map((call) => call.args)).toEqual([["a"]]);
    engine.dismisses[0].reject("Canal «\u00a0a\u00a0» refusé\u00a0: la synthèse n'est pas activée.");
    // La fenêtre le dit près des rangées ; pas tout en bas, hors de vue.
    expect(await dismissed).toEqual({ kind: "refused", text: "Canal «\u00a0a\u00a0» refusé\u00a0: la synthèse n'est pas activée." });
    expect(setup().error).toBeNull();
    expect(getState().toast).toBeNull();

    closeModal();
    const late = digestRoomChoice("a", false);
    engine.dismisses[1].reject("base verrouillée.");
    expect(await late).toEqual({ kind: "gone" });
    expect(getState().toast).toBe("Synthèse\u00a0: canal non écarté (base verrouillée.)");
  });

  // ------------------------------------------------ les canaux, d'après le moteur

  it("à l'ouverture, un canal coché que le moteur dit exclu ou qui n'est plus rejoint sort du brouillon, sans compter comme un changement", async () => {
    const joinedRooms: DigestState["joinedRooms"] = [
      { roomId: "a", exclusion: null },
      { roomId: "b", exclusion: "external" },
      { roomId: "d", exclusion: "direct" },
    ];
    await open(enabled({ joinedRooms, config: { ...CONFIG, scope: { kind: "selected", rooms: ["a", "b", "c", "d"] } } }));
    openDigestSetup();
    expect(setup().draft.rooms).toEqual(["a"]);
    setState({ toast: null });
    openModal("about");
    digestWindowGone();
    expect(getState().toast).toBeNull();
  });

  it("l'assistant ne coche d'avance que les canaux d'équipe que le moteur dit lisibles", async () => {
    const team = { invited: false, kind: "team", teamIds: [], name: "x" };
    await open(offered());
    engine.events?.digest({ ...offered(), joinedRooms: [{ roomId: "a", exclusion: null }, { roomId: "b", exclusion: "external" }] });
    setState({ channels: [{ ...team, id: "a" }, { ...team, id: "b" }, { ...team, id: "c" }] as never });
    openDigestSetup();
    expect(setup().draft.rooms).toEqual(["a"]);
  });

  // ------------------------------------------------ un enregistrement des réglages en vol

  it("un « Enregistrer » des réglages en vol : « Désactiver et effacer » attend sa réponse ; effacée ensuite, l'assistant remplacé : rien n'est dit perdu", async () => {
    await open(enabled());
    openDigestSetup();
    editDigestDraft({ model: "modele-1" });
    void saveDigest();
    closeModal();
    openDigestSetup();
    void disableDigest();
    expect(engine.disables).toHaveLength(0);
    engine.configures[0].resolve(enabled({ config: { ...CONFIG, service: { ...CONFIG.service, model: "modele-1" } } }));
    await settle();
    const disabled = disableDigest();
    engine.disables[0].resolve(offered());
    await disabled;
    openDigestSetup();
    expect(setup().kind).toBe("setup");
    editDigestDraft({ answers: { ...NO_ANSWERS, role: "Juriste" } });
    setState({ toast: null });
    openModal("about");
    digestWindowGone();
    expect(getState().toast).toBeNull();
  });

  // ------------------------------------------------ « Actualiser » arrêté, ou sans clé

  it("« Actualiser » arrêté par de nouveaux réglages n'est pas un échec ; refusé faute de clé confirmée, la vue propose de la saisir", async () => {
    await open(enabled());
    const stopped = runDigest();
    engine.runs[0].reject(DIGEST_STOPPED);
    await stopped;
    const line = digestStatus(getState().digest, getState().digestError);
    expect(line.error).toBe(false);
    expect(line.text).toMatch(/arrêtée/);

    const refused = runDigest();
    engine.runs[1].reject(NO_CONFIRMED_KEY);
    await refused;
    // Le moteur dit la clé absente par son état : la vue propose de la saisir.
    engine.events?.digest(enabled({ hasKey: false }));
    expect(digestStatus(getState().digest, getState().digestError)).toMatchObject({ error: true, needsKey: true });
    // La clé confirmée depuis : l'échec ne dit plus rien de vrai, « Actualiser » relance.
    engine.events?.digest(enabled());
    expect(digestStatus(getState().digest, getState().digestError)).toEqual({
      text: "Une clé est confirmée\u00a0: «\u00a0Actualiser\u00a0» relance la synthèse.",
      error: false,
    });
  });

  // ------------------------------------------------------------------ activer, enregistrer

  it("« Activer » : les réglages saisis partent sans bannière ; acceptés, la fenêtre se ferme sur la vue « Synthèse »", async () => {
    await open();
    await fill();
    editDigestDraft({ schedule: { kind: "daily", at: "07:30" } });
    const done = saveDigest();
    expect(setup().saving).toBe(true);
    expect(engine.configures[0].args[0]).toEqual({
      service: { baseUrl: URL_A, model: "modele", effort: null },
      scope: { kind: "selected", rooms: ["a"] },
      brief: buildBrief(NO_ANSWERS),
      answers: NO_ANSWERS,
      schedule: { kind: "daily", at: "07:30" },
      banner: false,
    });
    expect(engine.configures[0].args).toHaveLength(1);
    // Un second clic pendant l'attente ne repart pas.
    void saveDigest();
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
    const done = saveDigest();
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
    const done = saveDigest();
    engine.configures[0].resolve({ enabled: true });
    await done;
    expect(setup().error).toBe("réponse du moteur illisible.");
    expect(getState().digest.enabled).toBe(false);
  });

  it("« Enregistrer » : la fenêtre se ferme, un message le dit, la vue ne change pas, l'effort rangé est gardé", async () => {
    await open(enabled());
    openDigestSetup();
    editDigestDraft({ schedule: { kind: "every", hours: 4 } });
    const done = saveDigest();
    expect((engine.configures[0].args[0] as DigestConfig).service.effort).toBe("high");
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
    const done = saveDigest();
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
    const done = saveDigest();
    closeModal();
    openDigestSetup();
    engine.configures[0].reject("trop tard.");
    await done;
    expect(setup()).toMatchObject({ saving: false, error: null });
  });

  it("les modèles d'une vérification dépassée sont laissés : fenêtre rouverte, ou adresse changée entre-temps", async () => {
    await open(enabled());
    openDigestSetup();
    const first = checkDigestService();
    closeModal();
    openDigestSetup();
    engine.models[0].resolve(offer("ancien"));
    await first;
    expect(setup()).toMatchObject({ models: null, checking: false, modelsError: null });

    const second = checkDigestService();
    expect(setup().checking).toBe(true);
    editDigestDraft({ baseUrl: `${URL_A}/` });
    expect(setup().checking).toBe(false);
    engine.models[1].resolve(offer("de-l-ancienne-saisie"));
    await second;
    expect(setup().models).toBeNull();

    const third = checkDigestService();
    editDigestDraft({ baseUrl: URL_A });
    engine.models[2].reject("refus de l’ancienne saisie.");
    await third;
    expect(setup().modelsError).toBeNull();
  });

  it("la fenêtre fermée, sans être rouverte : ni les modèles ni l'essai arrivés ensuite n'entrent en mémoire, et rien n'est annoncé", async () => {
    await open(enabled());
    openDigestSetup();
    const checking = checkDigestService();
    const trying = tryDigest();
    closeModal();
    engine.models[0].resolve(offer("tardif-1", "tardif-2", "tardif-3"));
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
    await open(enabled());
    openDigestSetup();
    const done = tryDigest();
    closeModal();
    openDigestSetup();
    engine.previews[0].resolve(entry("tardive"));
    await done;
    expect(setup().trial).toEqual({ kind: "idle" });
  });

  it("un autre compte : ni l'acceptation ni les modèles du compte quitté n'y entrent", async () => {
    await open(enabled());
    openDigestSetup();
    editDigestDraft({ model: "modele-du-compte-quitte" });
    const saving = saveDigest();
    const checking = checkDigestService();
    engine.events?.session({ kind: "loggedOut", error: null });
    expect(getState().digestSetup).toBeNull();
    engine.events?.session({ kind: "ready", userId: "@autre:exemple.org", displayName: "Autre", avatar: null, verified: true });
    engine.initial = offered();
    await settle();
    openDigestSetup();
    engine.configures[0].resolve(enabled());
    engine.models[0].resolve(offer("modele-du-compte-quitte"));
    await saving;
    await checking;
    expect(getState().digest.enabled).toBe(false);
    expect(getState().modal).toBe("digest");
    expect(setup()).toMatchObject({ kind: "setup", models: null, saving: false });
    expect(setup().draft.baseUrl).toBe("");
  });

  // ------------------------------------------------------------------ vérifier, essayer

  it("« Vérifier » : les modèles du service, relus ; une liste vide ou un refus sont dits, et le modèle reste à saisir", async () => {
    await open(enabled());
    openDigestSetup();
    const first = checkDigestService();
    expect(setup().checking).toBe(true);
    engine.models[0].resolve(offer("m1", "m1", "m2", 3));
    await first;
    expect(setup()).toMatchObject({ checking: false, models: offer("m1", "m2"), modelsError: null });
    expect(getState().spoken).toBe("Service vérifié\u00a0: 2 modèles proposés.");

    const second = checkDigestService();
    engine.models[1].resolve(offer());
    await second;
    expect(setup()).toMatchObject({ models: null, modelsError: "le service ne propose aucun modèle utilisable." });

    const third = checkDigestService();
    expect(setup().modelsError).toBeNull();
    engine.models[2].reject("le service a refusé la clé (401).");
    await third;
    expect(setup()).toMatchObject({ checking: false, models: null, modelsError: "le service a refusé la clé (401)." });
  });

  it("« Essayer » : une synthèse d'essai, « rien à signaler », ou l'erreur ; jamais dans les synthèses gardées", async () => {
    await open(enabled());
    openDigestSetup();
    const first = tryDigest();
    expect(setup().trial).toEqual({ kind: "running" });
    void tryDigest();
    expect(engine.previews).toHaveLength(1);
    engine.previews[0].resolve(entry("essai"));
    await first;
    expect(setup().trial).toEqual({ kind: "entry", entry: entry("essai") });
    expect(getState().digest.entries).toEqual([]);

    const second = tryDigest();
    engine.previews[1].resolve(null);
    await second;
    expect(setup().trial).toEqual({ kind: "empty" });

    const third = tryDigest();
    engine.previews[2].reject("le modèle ne répond pas.");
    await third;
    expect(setup().trial).toEqual({ kind: "error", text: "le modèle ne répond pas." });

    // Une synthèse d'essai mal formée ne sera pas dessinée : elle viderait la page.
    const fourth = tryDigest();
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
    expect(setup()).toMatchObject({ saving: false, eraseError: "base verrouillée." });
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

  it("le téléchargement : l'avancée annoncée par le moteur, puis le moteur installé ; un second appel ne repart pas", async () => {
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
    expect(getState().spoken).toBe("Moteur de synthèse (iterion) téléchargé.");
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

  /** Chaque saisie dont l'essai dépend. L'adresse retouchée reste celle des réglages pour le moteur : un nouvel essai peut partir. */
  const TRIAL_INPUTS: [string, () => void][] = [
    ["l'adresse", () => editDigestDraft({ baseUrl: `${URL_A}/` })],
    ["le modèle", () => editDigestDraft({ model: "autre-modele" })],
    ["les canaux cochés", () => editDigestDraft({ rooms: ["a", "b"] })],
    ["« tous mes canaux »", () => editDigestDraft({ scope: "all", allRooms: ["a"] })],
    ["la consigne", () => editDigestDraft({ brief: "Autre consigne.", briefEdited: true })],
    ["« Reconstruire »", () => rebuildDigestBrief()],
    ["le rythme", () => editDigestDraft({ schedule: { kind: "daily", at: "09:00" } })],
    ["une réponse, la consigne retouchée", () => editDigestDraft({ answers: { ...NO_ANSWERS, role: "Juriste" } })],
  ];

  for (const [what, change] of TRIAL_INPUTS) {
    it(`l'essai montré s'efface quand change ${what}`, async () => {
      await open(enabled());
      openDigestSetup();
      editDigestDraft({ brief: "Ma consigne.", briefEdited: true });
      const done = tryDigest();
      engine.previews[0].resolve(entry("essai"));
      await done;
      expect(setup().trial.kind).toBe("entry");
      change();
      expect(setup().trial).toEqual({ kind: "idle" });
    });

    it(`l'essai en cours, puis change ${what} : sa réponse est laissée, sans rester « en cours », et un nouvel essai part`, async () => {
      await open(enabled());
      openDigestSetup();
      editDigestDraft({ brief: "Ma consigne.", briefEdited: true });
      const done = tryDigest();
      expect(setup().trial).toEqual({ kind: "running" });
      change();
      expect(setup().trial).toEqual({ kind: "idle" });
      engine.previews[0].resolve(entry("perimee"));
      await done;
      expect(setup().trial).toEqual({ kind: "idle" });
      void tryDigest();
      expect(engine.previews).toHaveLength(2);
      expect(setup().trial).toEqual({ kind: "running" });
    });
  }

  it("le refus d'un essai dépassé ne s'affiche pas sous la nouvelle saisie", async () => {
    await open(enabled());
    openDigestSetup();
    const done = tryDigest();
    editDigestDraft({ baseUrl: `${URL_A}/` });
    engine.previews[0].reject("refus de l’ancienne adresse.");
    await done;
    expect(setup().trial).toEqual({ kind: "idle" });
  });

  it("un essai dépassé, arrivé après un essai plus récent, n'efface pas le résultat de celui-ci", async () => {
    await open(enabled());
    openDigestSetup();
    const first = tryDigest();
    editDigestDraft({ baseUrl: `${URL_A}/` });
    const second = tryDigest();
    engine.previews[1].resolve(entry("pour-b"));
    await second;
    engine.previews[0].resolve(entry("pour-a"));
    await first;
    expect(setup().trial).toEqual({ kind: "entry", entry: entry("pour-b") });
  });

  it("une saisie que la demande d'essai n'emporte pas le laisse : l'étape, le consentement", async () => {
    await open(enabled());
    openDigestSetup();
    editDigestDraft({ brief: "Ma consigne.", briefEdited: true });
    const done = tryDigest();
    engine.previews[0].resolve(entry("essai"));
    await done;
    editDigestDraft({ step: 3 });
    editDigestDraft({ consent: false });
    expect(setup().trial.kind).toBe("entry");
  });

  it("« Vérifier » pendant un essai ne l'annule pas : l'essai aboutit, et ne reste pas « en cours »", async () => {
    await open(enabled());
    openDigestSetup();
    const trying = tryDigest();
    const checking = checkDigestService();
    engine.models[0].resolve(offer("modele"));
    await checking;
    engine.previews[0].resolve(entry("essai"));
    await trying;
    expect(setup().trial).toEqual({ kind: "entry", entry: entry("essai") });
    expect(setup().models).toEqual(offer("modele"));
  });

  it("« Vérifier » cliqué deux fois : une seule demande", async () => {
    await open(enabled());
    openDigestSetup();
    void checkDigestService();
    void checkDigestService();
    expect(engine.models).toHaveLength(1);
  });

  it("le refus tardif d'un essai, la fenêtre rouverte entre-temps, n'y entre pas", async () => {
    await open(enabled());
    openDigestSetup();
    const done = tryDigest();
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
    const accepted = saveDigest();
    closeModal();
    engine.configures[0].resolve(enabled());
    await accepted;
    expect(getState().toast).toBe("Synthèse activée.");

    engine.events?.digest(offered());
    openDigestSetup();
    editDigestDraft({ consent: true, baseUrl: URL_A, model: "modele", rooms: ["a"] });
    const refused = saveDigest();
    closeModal();
    engine.configures[1].reject("base verrouillée.");
    await refused;
    expect(getState().toast).toBe("Synthèse\u00a0: réglages non enregistrés (base verrouillée.)");
  });

  it("fermée pendant « Enregistrer » : l'enregistrement est dit", async () => {
    await open(enabled());
    openDigestSetup();
    const done = saveDigest();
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
      [() => saveDigest(), engine.configures],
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
    const done = saveDigest();
    editDigestDraft({ schedule: { kind: "daily", at: "07:00" } });
    engine.configures[0].resolve(enabled());
    await done;
    expect(getState().modal).toBe("digest");
    expect(setup()).toMatchObject({ saving: false, draft: { schedule: { kind: "daily", at: "07:00" } } });
    expect(setup().notice).toMatch(/^Les réglages ont été enregistrés tels qu’ils étaient au clic\./);
    expect(getState().toast).toBeNull();
    // Enregistrer de nouveau prend la saisie, et ferme.
    const again = saveDigest();
    expect(setup().notice).toBeNull();
    expect((engine.configures[1].args[0] as DigestConfig).schedule).toEqual({ kind: "daily", at: "07:00" });
    engine.configures[1].resolve(enabled());
    await again;
    expect(getState().modal).toBeNull();
  });

  it("une réponse changée pendant « Activer » : l'assistant reste, la Synthèse activée avec la saisie du clic", async () => {
    await open();
    await fill();
    const done = saveDigest();
    editDigestDraft({ answers: { ...NO_ANSWERS, role: "Juriste" } });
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
    const done = saveDigest();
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
    const done = saveDigest();
    closeModal();
    openDigestSetup();
    const reopened = setup().opening;
    editDigestDraft({ baseUrl: URL_B });
    engine.configures[0].resolve(enabled());
    await done;
    expect(getState().modal).toBe("digest");
    expect(setup()).toMatchObject({ kind: "settings", draft: { baseUrl: URL_A, rooms: ["a"] } });
    // Une ouverture neuve : la fenêtre est remontée, rien de la précédente n'y reste.
    expect(setup().opening).toBeGreaterThan(reopened);
  });

  it("rouverte pendant « Enregistrer » : la fenêtre repart de ce qui vient d'être rangé, pas de l'état d'avant", async () => {
    await open(enabled({ config: { ...CONFIG, scope: { kind: "all", rooms: ["a"], dismissed: [] } } }));
    openDigestSetup();
    editDigestDraft({ scope: "selected", rooms: ["a"] });
    const done = saveDigest();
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
    const done = saveDigest();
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
    const done = saveDigest();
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

  it("l'assistant pas encore activé, parti de l'écran : rien n'est dit perdu, et rouvert il retrouve la saisie", async () => {
    await open();
    await fill();
    editDigestDraft({ answers: { ...NO_ANSWERS, role: "Juriste" } });
    setState({ toast: null });
    openModal("switcher");
    digestWindowGone();
    expect(getState().toast).toBeNull();
    openDigestSetup();
    expect(setup().draft).toMatchObject({ baseUrl: URL_A, model: "modele", step: 5, answers: { role: "Juriste" } });
  });

  it("l'assistant parti de l'écran pendant « Activer », sans rien saisi depuis le clic : rien à dire", async () => {
    await open();
    await fill();
    void saveDigest();
    setState({ toast: null });
    openModal("switcher");
    digestWindowGone();
    expect(getState().toast).toBeNull();
  });

  it("les réglages partis de l'écran avec un changement : c'est dit ; sans rien de changé, non", async () => {
    await open(enabled());
    openDigestSetup();
    setState({ toast: null });
    openModal("switcher");
    digestWindowGone();
    expect(getState().toast).toBeNull();

    for (const change of [() => editDigestDraft({ model: "autre" }), () => editDigestDraft({ scope: "all" })]) {
      openDigestSetup();
      change();
      setState({ toast: null });
      openModal("switcher");
      digestWindowGone();
      expect(getState().toast).toBe("Les réglages de la Synthèse se sont fermés\u00a0: vos changements n’ont pas été enregistrés.");
    }
    // Ce que le message dit : rouverts, les réglages repartent du moteur.
    openDigestSetup();
    expect(model()).toBe("modele");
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
    await open(enabled());
    openDigestSetup();
    editDigestDraft({ model: "autre" });
    setState({ toast: "releve.txt n’a pas pu être envoyé" });
    setState({ modal: "uncleaned-files", modalRoom: null });
    digestWindowGone();
    expect(getState().toast).toBe(
      "releve.txt n’a pas pu être envoyé Les réglages de la Synthèse se sont fermés\u00a0: vos changements n’ont pas été enregistrés.",
    );
  });

  it("« Fermer » tranché sans que la fenêtre ait été à l'écran ne fait pas taire la fermeture suivante", async () => {
    await open(enabled());
    openDigestSetup();
    closeDigestSetup();
    openDigestSetup();
    editDigestDraft({ model: "autre" });
    setState({ toast: null });
    openModal("switcher");
    digestWindowGone();
    expect(getState().toast).toMatch(/^Les réglages de la Synthèse se sont fermés/);
  });

  // ---- ce que la fenêtre dit perdre suit la règle de sa question de fermeture

  const WIZARD_UNSAVED = "L’assistant de la Synthèse s’est fermé\u00a0: vos changements n’ont pas été enregistrés.";
  const SINCE_CLICK = "Les réglages de la Synthèse se sont fermés\u00a0: ce que vous avez changé depuis le clic n’a pas été pris en compte.";
  const REBUILT = "La fenêtre de la Synthèse a été remise à jour\u00a0: ce que vous y aviez saisi depuis n’a pas été gardé.";

  /** L'assistant resté ouvert après « Activer », sur une saisie faite pendant l'attente. */
  async function wizardKeptOpen() {
    await open();
    await fill();
    const done = saveDigest();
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

  it("l'assistant resté ouvert après « Activer », le changement défait, puis remplacé : rien à dire", async () => {
    await wizardKeptOpen();
    editDigestDraft({ ...draftOf(CONFIG), step: 5 });
    setState({ toast: null });
    openModal("about");
    digestWindowGone();
    expect(getState().toast).toBeNull();
  });

  it("fermée pendant « Enregistrer » après une saisie faite depuis le clic : dit ; sans saisie depuis, non", async () => {
    await open(enabled());
    openDigestSetup();
    editDigestDraft({ model: "modele-1" });
    void saveDigest();
    setState({ toast: null });
    closeModal();
    digestWindowGone();
    expect(getState().toast).toBeNull();

    engine.events?.session({ kind: "loggedOut", error: null });
    for (const since of [() => editDigestDraft({ model: "modele-2" }), () => editDigestDraft({ scope: "all" })]) {
      await open(enabled());
      openDigestSetup();
      editDigestDraft({ model: "modele-1" });
      void saveDigest();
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
      const done = saveDigest();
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
    const first = saveDigest();
    editDigestDraft({ model: "modele-2" });
    closeModal();
    digestWindowGone();
    engine.configures[0].resolve(enabled());
    await first;
    openDigestSetup();
    const second = saveDigest();
    closeModal();
    digestWindowGone();
    engine.configures[1].resolve(enabled());
    await second;
    expect(getState().toast).toBe("Réglages de la Synthèse enregistrés.");

    // Dite, puis la session quittée avant l'issue : le compte suivant ne l'entend pas.
    openDigestSetup();
    void saveDigest();
    editDigestDraft({ model: "modele-3" });
    closeModal();
    digestWindowGone();
    engine.events?.session({ kind: "loggedOut", error: null });
    await open(enabled());
    openDigestSetup();
    const next = saveDigest();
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
    setState({ toast: null });
    closeModal();
    digestWindowGone();
    expect(getState().toast).toBeNull();
  });

  it("rouverte pendant « Enregistrer », un réglage tapé entre-temps : acceptée, la fenêtre rebâtie dit l'issue PUIS ce qui s'y perd", async () => {
    await open(enabled());
    openDigestSetup();
    editDigestDraft({ model: "modele-1" });
    const done = saveDigest();
    closeModal();
    openDigestSetup();
    editDigestDraft({ model: "modele-2" });
    engine.configures[0].resolve(enabled({ config: { ...CONFIG, service: { ...CONFIG.service, model: "modele-1" } } }));
    await done;
    expect(getState().toast).toBe(`Réglages de la Synthèse enregistrés. ${REBUILT}`);
    expect(model()).toBe("modele-1");
  });

  it("rouverte pendant « Enregistrer » sans rien y taper : acceptée, seule l'issue est dite", async () => {
    await open(enabled());
    openDigestSetup();
    const done = saveDigest();
    closeModal();
    openDigestSetup();
    engine.configures[0].resolve(enabled());
    await done;
    expect(getState().toast).toBe("Réglages de la Synthèse enregistrés.");
  });

  it("rouverte pendant « Désactiver et effacer », un réglage tapé entre-temps : effacée, seule l'issue est dite, tout étant effacé", async () => {
    await open(enabled());
    openDigestSetup();
    const done = disableDigest();
    closeModal();
    openDigestSetup();
    editDigestDraft({ model: "autre" });
    engine.disables[0].resolve(offered());
    await done;
    expect(getState().toast).toBe("Synthèse désactivée\u00a0: réglages, clé et synthèses effacés.");
    expect(setup().kind).toBe("setup");
  });

  it("l'assistant pas encore activé, rebâti sur place : rien n'est dit perdu, les réponses sont gardées", async () => {
    await open();
    await fill();
    editDigestDraft({ answers: { ...NO_ANSWERS, role: "Juriste" } });
    setState({ toast: null });
    openDigestSetup();
    expect(getState().toast).toBeNull();
    expect(setup().draft).toMatchObject({ baseUrl: URL_A, step: 5, answers: { role: "Juriste" } });
  });

  it("le message ne se répète pas : deux fermetures de suite, un autre message affiché avant", async () => {
    await open(enabled());
    setState({ toast: "releve.txt n’a pas pu être envoyé" });
    for (let i = 0; i < 2; i++) {
      openDigestSetup();
      editDigestDraft({ model: "autre" });
      openModal("about");
      digestWindowGone();
    }
    await vi.advanceTimersByTimeAsync(200);
    expect(getState().toast).toBe(
      "releve.txt n’a pas pu être envoyé Les réglages de la Synthèse se sont fermés\u00a0: vos changements n’ont pas été enregistrés.",
    );
  });

  it("la déconnexion, la question posée par la fenêtre : tout est vidé, et le compte suivant n'hérite pas de la question", async () => {
    await open();
    await fill();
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
    expect(setup()).toMatchObject({ draft: { baseUrl: "" } });
  });

  // ------------------------------------------------ canaux quittés, état illisible, moteur

  it("un canal quitté sort des canaux cochés à l'ouverture, réglages comme assistant", async () => {
    await open(enabled({ config: { ...CONFIG, scope: { kind: "selected", rooms: ["a", "parti"] } } }));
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
    const done = tryDigest();
    engine.previews[0].reject("l’heure de la synthèse est illisible.");
    await done;
    expect(setup().trial.kind).toBe("error");
    editDigestDraft({ schedule: { kind: "daily", at: "09:00" } });
    expect(setup().trial).toEqual({ kind: "idle" });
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
    const done = saveDigest();
    closeModal();
    digestWindowGone();
    openDigestSetup();
    editDigestDraft({ model: "modele-2" });
    engine.configures[0].resolve(enabled({ config: { ...CONFIG, service: { ...CONFIG.service, model: "modele-1" } } }));
    await done;
    await vi.advanceTimersByTimeAsync(300);
    expect(getState().toast).toBe(`${SAVED} ${REBUILT_WINDOW}`);
  });

  it("la perte d'un compte, dite pendant son enregistrement, n'est pas redite au compte suivant même si son enregistrement à lui part avant", async () => {
    await open(enabled());
    openDigestSetup();
    void saveDigest();
    editDigestDraft({ model: "modele-A" });
    closeModal();
    digestWindowGone();
    expect(getState().toast).toMatch(/depuis le clic/);
    engine.events?.session({ kind: "loggedOut", error: null });
    setState({ toast: null });
    await open(enabled());
    openDigestSetup();
    const next = saveDigest();
    engine.configures[engine.configures.length - 1].resolve(enabled());
    await next;
    expect(getState().toast).toBe(SAVED);
  });

  it("« Enregistrer » accepté fenêtre ouverte (saisie pendant l'attente), puis « Désactiver et effacer » fermé : rien n'est dit perdu", async () => {
    await open(enabled());
    openDigestSetup();
    editDigestDraft({ model: "modele-1" });
    const done = saveDigest();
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
    void saveDigest();
    engine.events?.session({ kind: "loggedOut", error: null });
    await open(enabled());
    openDigestSetup();
    void disableDigest();
    setState({ toast: null });
    closeModal();
    digestWindowGone();
    expect(getState().toast).toBeNull();
  });

  it("un enregistrement du compte A en vol, compte B : son assistant remplacé, une réponse changée : rien n'est dit, pas « depuis le clic »", async () => {
    await open(enabled());
    openDigestSetup();
    editDigestDraft({ model: "modele-A" });
    void saveDigest();
    engine.events?.session({ kind: "loggedOut", error: null });
    await open();
    await fill();
    editDigestDraft({ answers: { ...NO_ANSWERS, role: "Juriste" } });
    setState({ toast: null });
    openModal("about");
    digestWindowGone();
    expect(getState().toast).toBeNull();
  });

  it("enregistré fenêtre ouverte, puis le réglage remis à sa valeur d'ouverture pendant l'attente : remplacée, ce changement est dit perdu", async () => {
    await open(enabled());
    openDigestSetup();
    editDigestDraft({ model: "modele-1" });
    const done = saveDigest();
    editDigestDraft({ model: "modele" });
    engine.configures[0].resolve(enabled({ config: { ...CONFIG, service: { ...CONFIG.service, model: "modele-1" } } }));
    await done;
    expect(setup().notice).not.toBeNull();
    setState({ toast: null });
    openModal("about");
    digestWindowGone();
    expect(getState().toast).toBe("Les réglages de la Synthèse se sont fermés\u00a0: vos changements n’ont pas été enregistrés.");
  });

  // -------------------------------------- rangés, mais la fenêtre de confirmation ne s'est pas ouverte

  const NOT_OPENED = "fenêtre de confirmation de l'adresse non ouverte: la fenêtre n'a pas pu être créée.";
  const SAVED_NOT_OPENED =
    "Synthèse enregistrée, mais la fenêtre de confirmation ne s’est pas ouverte (fenêtre de confirmation de l'adresse non ouverte: la fenêtre n'a pas pu être créée.)\u00a0: «\u00a0Rouvrir la fenêtre de confirmation\u00a0» la rouvre.";
  /** Ce que le moteur range de ce qui lui a été envoyé, et annonce, avant d'ouvrir la fenêtre. */
  const stored = (sent: DigestConfig, over: Partial<DigestState> = {}) => waiting({ config: sent, pendingAddress: sent.service.baseUrl, ...over });

  it("« Activer » rangé, la fenêtre de confirmation non ouverte : pas un refus ; les réglages prennent la place et disent comment la rouvrir", async () => {
    await open();
    await fill();
    void saveDigest();
    const sent = engine.configures[0].args[0] as DigestConfig;
    engine.events?.digest(stored(sent));
    engine.configures[0].reject(NOT_OPENED);
    await settle();
    expect(setup().kind).toBe("settings");
    expect(setup().error).toBeNull();
    expect(setup().notice).toBe(SAVED_NOT_OPENED);
    expect(getState().spoken).toBe(SAVED_NOT_OPENED);
    // La clé confirmée ensuite : « Synthèse activée. » est dit, et la vue s'ouvre.
    engine.events?.digest(stored(sent, { hasKey: true, pendingAddress: null }));
    expect(getState().spoken).toBe("Synthèse activée.");
    expect(getState()).toMatchObject({ modal: null, view: "digest", digestSetup: null });
  });

  it("« Enregistrer » vers une autre adresse, rangé mais la fenêtre non ouverte, la fenêtre fermée : un message le dit, pas un refus", async () => {
    await open(enabled());
    openDigestSetup();
    editDigestDraft({ baseUrl: URL_B });
    void saveDigest();
    const sent = engine.configures[0].args[0] as DigestConfig;
    closeModal();
    engine.events?.digest(stored(sent));
    engine.configures[0].reject(NOT_OPENED);
    await settle();
    expect(getState().toast).toBe(SAVED_NOT_OPENED);
    expect(getState().digestSetup).toBeNull();
  });

  it("la même erreur sans réglages rangés depuis le clic, ou avec d'autres : c'est un refus", async () => {
    await open();
    await fill();
    void saveDigest();
    engine.configures[0].reject(NOT_OPENED);
    await settle();
    expect(setup().error).toBe(NOT_OPENED);
    expect(setup().notice).toBeNull();
    // Un état reçu depuis le clic, mais pas ce qui a été envoyé (une autre consigne) : un refus aussi.
    void saveDigest();
    const sent = engine.configures[1].args[0] as DigestConfig;
    engine.events?.digest(stored({ ...sent, brief: "Une autre consigne." }));
    engine.configures[1].reject(NOT_OPENED);
    await settle();
    expect(setup().error).toBe(NOT_OPENED);
  });

  it("une écriture en panne annonce l'état d'avant, qui ne diffère que par un canal ou une réponse : c'est un refus, le canal retiré ne revient pas", async () => {
    // Rangés par une page : la bannière part toujours à false. Seul le changement de l'agent diffère.
    const before: DigestConfig = { ...CONFIG, banner: false, scope: { kind: "selected", rooms: ["a", "b"] } };
    for (const change of [() => editDigestDraft({ rooms: ["a"] }), () => editDigestDraft({ answers: { ...NO_ANSWERS, role: "Juriste" } })]) {
      await open(waiting({ config: before }));
      openDigestSetup();
      change();
      void saveDigest();
      // Le moteur annonce l'état qu'il garde (l'ancien), puis rend l'erreur de l'écriture.
      engine.events?.digest(waiting({ config: before }));
      engine.configures[0].reject("écriture des réglages\u00a0: base verrouillée.");
      await settle();
      expect(setup().notice).toBeNull();
      expect(setup().error).toBe("écriture des réglages\u00a0: base verrouillée.");
      expect(setup().draft).not.toEqual(draftFromConfig(before));
      engine.events?.session({ kind: "loggedOut", error: null });
      engine.configures.length = 0;
    }
  });

  it("rangés malgré la fenêtre, une saisie faite pendant la demande reste, et la fenêtre dit de l'enregistrer", async () => {
    await open(enabled());
    openDigestSetup();
    editDigestDraft({ baseUrl: URL_B });
    void saveDigest();
    const sent = engine.configures[0].args[0] as DigestConfig;
    editDigestDraft({ model: "modele-tape-pendant" });
    engine.events?.digest(stored(sent));
    engine.configures[0].reject(NOT_OPENED);
    await settle();
    expect(setup().draft.model).toBe("modele-tape-pendant");
    expect(setup().notice).toMatch(/^Synthèse enregistrée, mais la fenêtre de confirmation ne s’est pas ouverte .* enregistrez de nouveau\.$/);
  });

  it("rangés malgré la fenêtre, la fenêtre fermée après une saisie : le message dit aussi ce qui s'est perdu", async () => {
    await open(enabled());
    openDigestSetup();
    editDigestDraft({ baseUrl: URL_B });
    void saveDigest();
    const sent = engine.configures[0].args[0] as DigestConfig;
    editDigestDraft({ model: "modele-tape-pendant" });
    openModal("about");
    digestWindowGone();
    engine.events?.digest(stored(sent));
    engine.configures[0].reject(NOT_OPENED);
    await settle();
    expect(getState().toast).toMatch(/^Synthèse enregistrée, mais la fenêtre de confirmation ne s’est pas ouverte .* Les réglages de la Synthèse se sont fermés/);
  });

  it("réglages déjà en attente de leur fenêtre, renvoyés tels quels et refusés sans état nouveau : c'est un refus", async () => {
    await open(waiting());
    openDigestSetup();
    editDigestDraft({ model: "modele-2" });
    editDigestDraft({ model: "modele" });
    void saveDigest();
    engine.configures[0].reject(NOT_OPENED);
    await settle();
    expect(setup().error).toBe(NOT_OPENED);
    expect(setup().notice).toBeNull();
  });

  it("l'assistant rouvert pendant « Activer », une réponse changée, remplacé, puis l'activation refusée : le refus seul ; rouvert, la réponse est là", async () => {
    await open();
    await fill();
    void saveDigest();
    closeModal();
    digestWindowGone();
    openDigestSetup();
    editDigestDraft({ answers: { ...NO_ANSWERS, role: "Juriste" } });
    openModal("about");
    digestWindowGone();
    engine.configures[0].reject(new Error("le service a refusé."));
    await vi.waitFor(() => expect(getState().toast).toBe("Synthèse\u00a0: réglages non enregistrés (le service a refusé.)"));
    openDigestSetup();
    expect(setup().draft.answers.role).toBe("Juriste");
  });

  it("des réglages rouverts pendant « Enregistrer », changés, remplacés, puis refusés : le refus, et ce qui s'est perdu", async () => {
    await open(enabled());
    openDigestSetup();
    editDigestDraft({ model: "modele-2" });
    void saveDigest();
    closeModal();
    digestWindowGone();
    openDigestSetup();
    editDigestDraft({ model: "modele-3" });
    openModal("about");
    digestWindowGone();
    engine.configures[0].reject(new Error("le service a refusé."));
    await vi.waitFor(() => expect(getState().toast).toMatch(/^Synthèse\u00a0: réglages non enregistrés \(le service a refusé\.\) Les réglages de la Synthèse se sont fermés/));
  });

  it("l'assistant rouvert pendant « Activer » sans rien y changer, puis remplacé : rien n'est dit ; une réponse changée seule : dit", async () => {
    for (const [change, said] of [
      [() => {}, null],
      [() => editDigestDraft({ answers: { ...NO_ANSWERS, role: "Juriste" } }), "L’assistant de la Synthèse s’est fermé\u00a0: ce que vous avez changé depuis le clic n’a pas été pris en compte."],
    ] as const) {
      await open();
      await fill();
      void saveDigest();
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
  // ------------------------------------------- une seule demande en vol : « Activer », « Enregistrer », « Désactiver »

  it("rouverte pendant « Enregistrer » : ni « Enregistrer » ni « Désactiver et effacer » ne partent ; sa réponse rebâtit la fenêtre sur ce qui est rangé", async () => {
    await open(enabled());
    openDigestSetup();
    editDigestDraft({ model: "modele-a" });
    void saveDigest();
    const first = engine.configures[0].args[0] as DigestConfig;
    closeModal();
    digestWindowGone();
    openDigestSetup();
    expect(getState().digestPending).toBe(true);
    editDigestDraft({ model: "modele-b" });
    void saveDigest();
    void disableDigest();
    expect(engine.configures).toHaveLength(1);
    expect(engine.disables).toHaveLength(0);
    expect(setup().saving).toBe(false);
    engine.events?.digest(enabled({ config: first }));
    engine.configures[0].resolve(enabled({ config: first }));
    await settle();
    expect(getState().digestPending).toBe(false);
    expect(setup().saving).toBe(false);
    expect(model()).toBe("modele-a");
    // La réponse venue, la fenêtre envoie de nouveau : ce qui est rangé.
    void saveDigest();
    expect((engine.configures[1].args[0] as DigestConfig).service.model).toBe("modele-a");
  });

  it("rouverte pendant « Enregistrer » vers une autre adresse, rangée malgré la fenêtre de confirmation : la fenêtre rouverte repart de l'adresse rangée, l'issue est dite", async () => {
    await open(enabled());
    openDigestSetup();
    editDigestDraft({ baseUrl: URL_B });
    void saveDigest();
    const first = engine.configures[0].args[0] as DigestConfig;
    closeModal();
    digestWindowGone();
    openDigestSetup();
    engine.events?.digest(waiting({ config: first, pendingAddress: first.service.baseUrl }));
    engine.configures[0].reject("fenêtre de confirmation de l'adresse non ouverte: la fenêtre n'a pas pu être créée.");
    await settle();
    expect(getState().digestPending).toBe(false);
    expect(setup().draft.baseUrl).toBe(URL_B);
    expect(getState().toast).toMatch(/^Synthèse enregistrée, mais la fenêtre de confirmation ne s’est pas ouverte/);
  });

  it("rouverts pendant « Désactiver et effacer » : « Enregistrer » ne part pas ; effacée, la fenêtre redevient l'assistant, et la demande suivante part", async () => {
    await open(enabled());
    openDigestSetup();
    void disableDigest();
    closeModal();
    digestWindowGone();
    openDigestSetup();
    editDigestDraft({ model: "modele-b" });
    void saveDigest();
    expect(engine.configures).toHaveLength(0);
    engine.events?.digest(offered());
    engine.disables[0].resolve(offered());
    await settle();
    expect(getState().digestPending).toBe(false);
    expect(setup().kind).toBe("setup");
  });

  it("l'attente se lève à chaque issue : refus, refus en direct, rangée malgré la fenêtre, et la demande d'un compte quitté ne lève pas celle du suivant", async () => {
    await open(enabled());
    openDigestSetup();
    void saveDigest();
    engine.configures[0].reject("le service a refusé.");
    await settle();
    expect(getState().digestPending).toBe(false);
    void disableDigest();
    engine.disables[0].reject("écriture\u00a0: base verrouillée.");
    await settle();
    expect(getState().digestPending).toBe(false);
    expect(setup().eraseError).toBe("écriture\u00a0: base verrouillée.");
    // Une demande en vol, puis la déconnexion et un autre compte : sa demande part, et la réponse tardive de l'ancien ne lève pas son attente.
    void saveDigest();
    const leftOver = engine.configures[1];
    engine.events?.session({ kind: "loggedOut", error: null });
    expect(getState().digestPending).toBe(false);
    await open(enabled());
    openDigestSetup();
    void saveDigest();
    expect(getState().digestPending).toBe(true);
    leftOver.resolve(enabled());
    await settle();
    expect(getState().digestPending).toBe(true);
    engine.configures.length = 0;
  });
  // ------------------------------------------- garantie : tous les entrelacements courts d'actions et de réponses

  it("garantie : depuis l'assistant, les réglages ou la vue illisible, toutes les suites de cinq pas (saisir, enregistrer, désactiver, rouvrir, fermer, accepter, refuser, refus annoncé) : une demande à la fois, l'attente suit la file, et à chaque pas la fenêtre inactive dit ce qui est rangé", { timeout: 300_000 }, async () => {
    type Step = "saisir" | "enregistrer" | "désactiver" | "rouvrir" | "fermer" | "accepter" | "refuser" | "refuser-annoncé";
    const ALL: Step[] = ["saisir", "enregistrer", "désactiver", "rouvrir", "fermer", "accepter", "refuser", "refuser-annoncé"];
    const LENGTH = 5;
    const STARTS = ["réglages", "assistant", "illisible"];
    const fails = new Map<string, { n: number; example: string }>();
    let explored = 0;
    const note = (what: string, where: string) => {
      const f = fails.get(what);
      if (f) f.n++;
      else fails.set(what, { n: 1, example: where });
    };
    const NOT_OPENED = "fenêtre de confirmation de l'adresse non ouverte: la fenêtre n'a pas pu être créée.";
    async function play(start: string, steps: Step[]) {
      const queue: { kind: "configure" | "disable"; at: number; from: number }[] = [];
      let typed = 0;
      const edited = new Set<number>();
      const where = `${start}: ${steps.join(" → ")}`;
      const check = (moment: string) => {
        const st = getState();
        const s = st.digestSetup;
        if (st.modal !== "digest" || !s || st.digestPending || st.digestUnreadable !== null) return;
        const on = st.digest.enabled && !!st.digest.config;
        const tag = `kind=${s.kind}|enabled=${on}|err=${s.error !== null}|notice=${s.notice !== null}|edited=${edited.has(s.opening)}|saving=${s.saving}`;
        // Seule exception voulue : l'assistant resté ouvert, une fois activé, sur ce qui y a été saisi (la fenêtre
        // rouvrira sur les réglages, sans cette saisie).
        const keptWizard = s.kind === "setup" && on && edited.has(s.opening);
        if (s.kind !== (on ? "settings" : "setup") && !keptWizard) note(`${moment} genre ≠ état : ${tag}`, where);
        if (on && s.kind === "settings" && !edited.has(s.opening) && s.error === null && s.notice === null && draftChanged(s.draft, st.digest.config!, st.digest)) {
          note(`${moment} brouillon ≠ rangé : ${tag}`, where);
        }
        if (s.saving) note(`${moment} « en cours » sans attente : ${tag}`, where);
        if (st.digestErasing && !st.digestPending) note(`${moment} effacement déclaré sans attente`, where);
      };
      const respond = async (mode: "ok" | "ko" | "annoncé") => {
        const head = queue.shift();
        if (!head) return;
        if (head.kind === "configure") {
          const sent = engine.configures[head.at].args[0] as DigestConfig;
          if (mode === "ok") {
            engine.events?.digest(enabled({ config: sent }));
            engine.configures[head.at].resolve(enabled({ config: sent }));
          } else if (mode === "ko") engine.configures[head.at].reject("le service a refusé.");
          else {
            engine.events?.digest(waiting({ config: sent, pendingAddress: sent.service.baseUrl }));
            engine.configures[head.at].reject(NOT_OPENED);
          }
        } else if (mode === "ok") {
          engine.events?.digest(offered());
          engine.disables[head.at].resolve(offered());
        } else {
          // Refus annoncé : l'effacement partiel a désactivé la Synthèse, puis l'erreur.
          if (mode === "annoncé") engine.events?.digest(offered());
          engine.disables[head.at].reject("écriture\u00a0: base verrouillée.");
        }
        await settle();
        // Un effacement refusé est dit : par un message, ou dans une fenêtre à l'écran qui affiche son refus
        // (les réglages, la vue illisible ; l'assistant ne l'affiche pas).
        if (head.kind === "disable" && mode !== "ok") {
          // Un message identique au précédent est vidé, puis réécrit 100 ms plus tard (pour qu'un lecteur d'écran le relise).
          await vi.advanceTimersByTimeAsync(150);
          const st = getState();
          const shown = st.modal === "digest" ? st.digestSetup : null;
          const inWindow = !!shown?.eraseError && (shown.kind === "settings" || st.digestUnreadable !== null);
          if (!/désactivation a échoué/.test(st.toast ?? "") && !inWindow) note("refus d'effacement tu", where);
        }
      };
      for (const step of steps) {
        const s = getState().digestSetup;
        const open = getState().modal === "digest" && !!s;
        const counts = [engine.configures.length, engine.disables.length];
        if (step === "saisir" && open) {
          editDigestDraft({ model: `modele-${++typed}` });
          edited.add(s.opening);
        } else if (step === "enregistrer" && open) void saveDigest();
        // « Désactiver et effacer » ne s'offre que dans les réglages et la vue illisible.
        else if (step === "désactiver" && open && (s.kind === "settings" || getState().digestUnreadable !== null)) void disableDigest();
        else if (step === "rouvrir") {
          closeModal();
          digestWindowGone();
          openDigestSetup();
        } else if (step === "fermer") {
          if (open) {
            closeModal();
            digestWindowGone();
          }
        } else if (step === "accepter") await respond("ok");
        else if (step === "refuser") await respond("ko");
        else if (step === "refuser-annoncé") await respond("annoncé");
        if (s && engine.configures.length > counts[0]) queue.push({ kind: "configure", at: counts[0], from: s.opening });
        if (s && engine.disables.length > counts[1]) queue.push({ kind: "disable", at: counts[1], from: s.opening });
        if (queue.length > 1) note("I0 deux demandes en vol", where);
        if (getState().digestPending !== queue.length > 0) note(`attente ≠ file : pending=${getState().digestPending} file=${queue.length}`, where);
        check("pas");
      }
      while (queue.length) await respond("ok");
      await settle();
      const end = getState();
      if (end.digestPending) note("fin : attente restée", where);
      if (end.digestSetup?.saving && end.modal === "digest") note("fin : fenêtre « en cours »", where);
      check("fin");
      explored++;
    }
    async function walk(start: string, prefix: Step[]) {
      if (prefix.length === LENGTH) {
        if (start === "réglages") {
          await open(enabled());
          openDigestSetup();
        } else if (start === "illisible") {
          engine.unreadable = "synthèses rangées illisibles.";
          await open(enabled());
          engine.unreadable = null;
          openDigestSetup();
        } else {
          await open();
          await fill();
        }
        await play(start, prefix);
        engine.events?.session({ kind: "loggedOut", error: null });
        engine.configures.length = 0;
        engine.disables.length = 0;
        setState({ toast: null, spoken: null });
        return;
      }
      for (const step of ALL) await walk(start, [...prefix, step]);
    }
    for (const start of STARTS) await walk(start, []);
    const report = [...fails].map(([what, f]) => `${f.n}× ${what}\n      ex. ${f.example}`).join("\n");
    expect(explored).toBe(STARTS.length * ALL.length ** LENGTH);
    expect(report).toBe("");
  });
  // ------------------------------------------- l'attente et les effacements à mi-chemin

  it("la démo relancée pendant « Enregistrer » : l'attente tombe ; la réponse tardive ne lève pas celle de la demande suivante", async () => {
    await open(enabled());
    openDigestSetup();
    void saveDigest();
    const leftOver = engine.configures[0];
    expect(getState().digestPending).toBe(true);
    await open(enabled());
    expect(getState().digestPending).toBe(false);
    openDigestSetup();
    void saveDigest();
    expect(engine.configures).toHaveLength(2);
    leftOver.resolve(enabled());
    await settle();
    expect(getState().digestPending).toBe(true);
    engine.configures[1].resolve(enabled());
    await settle();
    expect(getState().digestPending).toBe(false);
  });

  it("« Désactiver » d'un compte quitté, puis « Désactiver » du suivant : la réponse tardive ne lève pas son attente", async () => {
    await open(enabled());
    openDigestSetup();
    void disableDigest();
    const leftOver = engine.disables[0];
    engine.events?.session({ kind: "loggedOut", error: null });
    await open(enabled());
    openDigestSetup();
    void disableDigest();
    expect(engine.disables).toHaveLength(2);
    expect(getState().digestPending).toBe(true);
    leftOver.resolve(offered());
    await settle();
    expect(getState().digestPending).toBe(true);
    expect(getState().digestErasing).toBe(true);
    engine.disables.length = 0;
  });

  it("« Enregistrer » d'un compte quitté, puis « Désactiver » du suivant : la réponse tardive ne lève pas son attente", async () => {
    await open(enabled());
    openDigestSetup();
    void saveDigest();
    const leftOver = engine.configures[0];
    engine.events?.session({ kind: "loggedOut", error: null });
    await open(enabled());
    openDigestSetup();
    void disableDigest();
    expect(getState().digestPending).toBe(true);
    leftOver.resolve(enabled());
    await settle();
    expect(getState().digestPending).toBe(true);
    engine.configures.length = 0;
    engine.disables.length = 0;
  });

  it("rouverts pendant « Désactiver et effacer », l'effacement refusé à mi-chemin (désactivée) : la fenêtre ne reste pas les réglages", async () => {
    await open(enabled());
    openDigestSetup();
    void disableDigest();
    closeModal();
    digestWindowGone();
    openDigestSetup();
    expect(setup().kind).toBe("settings");
    // Le moteur efface valeur par valeur, annonce l'état réel, puis rend la première erreur.
    engine.events?.digest(offered());
    engine.disables[0].reject("écriture\u00a0: base verrouillée.");
    await settle();
    // Rebâtie en assistant : « Enregistrer » ne peut plus renvoyer les réglages d'avant, qui la réactiveraient.
    expect(setup()).toMatchObject({ kind: "setup", saving: false });
    expect(getState().digestPending).toBe(false);
    expect(getState().toast).toMatch(/^Synthèse\u00a0: la désactivation a échoué \(écriture\u00a0: base verrouillée\.\)/);
  });

  it("« Désactiver et effacer » refusé à mi-chemin dans sa fenêtre (désactivée) : l'assistant prend la place des réglages, et le refus est dit", async () => {
    await open(enabled());
    openDigestSetup();
    void disableDigest();
    engine.events?.digest(offered());
    engine.disables[0].reject("écriture\u00a0: base verrouillée.");
    await settle();
    expect(setup()).toMatchObject({ kind: "setup", saving: false });
    expect(getState().toast).toMatch(/^Synthèse\u00a0: la désactivation a échoué/);
    // Refusé sans rien effacer : la fenêtre reste les réglages, et dit le refus.
    engine.events?.session({ kind: "loggedOut", error: null });
    engine.disables.length = 0;
    await open(enabled());
    openDigestSetup();
    void disableDigest();
    engine.disables[0].reject("écriture\u00a0: base verrouillée.");
    await settle();
    expect(setup()).toMatchObject({ kind: "settings", saving: false, eraseError: "écriture\u00a0: base verrouillée." });
  });
  // ------------------------------------------- effacement à mi-chemin : l'issue, puis la perte

  it("réglages rouverts pendant l'effacement, modèle changé, refus à mi-chemin : l'assistant prend la place, et le refus est dit", async () => {
    await open(enabled());
    openDigestSetup();
    void disableDigest();
    closeModal();
    digestWindowGone();
    openDigestSetup();
    editDigestDraft({ model: "modele-x" });
    engine.events?.digest(offered());
    engine.disables[0].reject("écriture\u00a0: base verrouillée.");
    await settle();
    expect(setup().kind).toBe("setup");
    expect(getState().toast).toMatch(/^Synthèse\u00a0: la désactivation a échoué \(écriture\u00a0: base verrouillée\.\)/);
  });

  it("illisible jamais lue (setup), rouverte et saisie ; refus annoncé ACTIVÉE : le refus, puis la perte", async () => {
    engine.unreadable = "synthèses rangées illisibles.";
    await open(enabled());
    openDigestSetup();
    expect(getState().digestUnreadable).not.toBeNull();
    expect(setup().kind).toBe("setup");
    void disableDigest();
    closeModal();
    digestWindowGone();
    openDigestSetup();
    engine.unreadable = null;
    editDigestDraft({ model: "modele-x" });
    engine.events?.digest(enabled());
    engine.disables[0].reject("écriture\u00a0: base verrouillée.");
    await settle();
    const toast = getState().toast ?? "";
    expect(setup().kind).toBe("settings");
    expect(toast).toMatch(/^Synthèse\u00a0: la désactivation a échoué .*n’a pas été gardé\.$/);
  });
  // ------------------------------------------- un effacement refusé : la vue relue, un refus identique

  /** La session revient (« prêt ») : la Synthèse se relit. */
  const READY = { kind: "ready", userId: ME, displayName: "Moi", avatar: null, verified: true } as const;

  it("illisible, puis relue activée, effacement en vol ; saisie ; refusé sans rien effacer : la saisie reste, le refus est dans la fenêtre", async () => {
    await open(enabled());
    openDigestSetup();
    engine.unreadable = "synthèses rangées illisibles.";
    engine.events?.session(READY);
    await settle();
    expect(getState().digestUnreadable).not.toBeNull();
    expect(setup().kind).toBe("settings");
    void disableDigest();
    engine.unreadable = null;
    engine.events?.session(READY);
    await settle();
    expect(getState().digestUnreadable).toBeNull();
    const opening = setup().opening;
    editDigestDraft({ model: "modele-x" });
    engine.disables[0].reject("écriture\u00a0: base verrouillée.");
    await settle();
    await vi.advanceTimersByTimeAsync(150);
    expect(setup().opening).toBe(opening);
    expect(setup().draft.model).toBe("modele-x");
    expect(setup().eraseError).toBe("écriture\u00a0: base verrouillée.");
    expect(getState().toast ?? "").not.toMatch(/désactivation a échoué/);
  });

  it("illisible jamais lue, effacement en vol ; la session la relit désactivée, sans événement : le refus est dit", async () => {
    engine.unreadable = "synthèses rangées illisibles.";
    await open(enabled());
    openDigestSetup();
    expect(setup().kind).toBe("setup");
    void disableDigest();
    engine.unreadable = null;
    engine.initial = offered();
    engine.events?.session(READY);
    await settle();
    expect(getState().digestUnreadable).toBeNull();
    engine.disables[0].reject("écriture\u00a0: base verrouillée.");
    await settle();
    await vi.advanceTimersByTimeAsync(150);
    expect(getState().toast ?? "").toMatch(/désactivation a échoué/);
  });

  it("illisible jamais lue, premier refus dit hors fenêtre ; second effacement annoncé activé, avec une saisie : le refus est dit, pas recouvert par la perte", async () => {
    engine.unreadable = "synthèses rangées illisibles.";
    await open(enabled());
    openDigestSetup();
    expect(setup().kind).toBe("setup");
    void disableDigest();
    closeModal();
    digestWindowGone();
    openDigestSetup();
    engine.disables[0].reject("écriture\u00a0: base verrouillée.");
    await settle();
    expect(getState().toast).toMatch(/désactivation a échoué/);
    void disableDigest();
    engine.unreadable = null;
    engine.events?.digest(enabled());
    editDigestDraft({ model: "modele-x" });
    engine.disables[1].reject("écriture\u00a0: base verrouillée.");
    await settle();
    await vi.advanceTimersByTimeAsync(150);
    expect(getState().toast ?? "").toMatch(/désactivation a échoué/);
    expect(getState().toast).toContain("ce que vous y aviez saisi depuis n’a pas été gardé");
  });

  it("deux refus identiques dits par message : le second est redit, vidé puis réécrit", async () => {
    await open(enabled());
    openDigestSetup();
    void disableDigest();
    closeModal();
    digestWindowGone();
    openDigestSetup();
    engine.disables[0].reject("écriture\u00a0: base verrouillée.");
    await settle();
    expect(getState().toast).toMatch(/désactivation a échoué/);
    void disableDigest();
    closeModal();
    digestWindowGone();
    openDigestSetup();
    engine.disables[1].reject("écriture\u00a0: base verrouillée.");
    await settle();
    expect(getState().toast).toBeNull();
    await vi.advanceTimersByTimeAsync(150);
    expect(getState().toast ?? "").toMatch(/désactivation a échoué/);
  });

});
