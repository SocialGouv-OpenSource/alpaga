// @vitest-environment jsdom
// La fenêtre de la Synthèse sans clé (#1023) : la fenêtre dessinée pour de vrai (React, jsdom),
// le moteur remplacé par un faux qui note chaque demande. Ce que la page envoie (aucune clé,
// aucun champ où en taper une), la fenêtre de confirmation demandée au moteur, et les canaux
// que la page propose d'après le moteur.

import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, onTestFinished, vi, type MockInstance } from "vitest";
import type { Modal } from "../lib/store";
import type { Backend, BackendEvents, Channel, DigestConfig, DigestEntry, DigestState, Engine } from "../lib/types";

interface Pending<Args> {
  args: Args;
  resolve: (value: unknown) => void;
  reject: (e: unknown) => void;
}

const engine = vi.hoisted(() => {
  // theme.ts lit matchMedia dès son chargement ; jsdom ne l'a pas.
  const g = globalThis as unknown as { matchMedia?: unknown };
  g.matchMedia ??= (media: string) => ({
    matches: false,
    media,
    onchange: null,
    addEventListener: () => {},
    removeEventListener: () => {},
    addListener: () => {},
    removeListener: () => {},
    dispatchEvent: () => false,
  });
  return {
    events: null as BackendEvents | null,
    initial: undefined as unknown,
    iterion: undefined as unknown,
    // Chaque demande garde tous ses arguments : une clé passée en plus se verrait.
    models: [] as Pending<unknown[]>[],
    previews: [] as Pending<unknown[]>[],
    configures: [] as Pending<unknown[]>[],
    disables: [] as Pending<unknown[]>[],
    requests: [] as Pending<unknown[]>[],
    includes: [] as Pending<unknown[]>[],
    dismisses: [] as Pending<unknown[]>[],
    /** Chaque téléchargement du moteur de synthèse demandé : l'essai y répond quand il le décide. */
    installs: [] as Pending<unknown[]>[],
    /** Lectures de `digestState` qui échouent encore, comme une valeur illisible. */
    unreadable: 0,
  };
});

vi.mock("../lib/demo", () => {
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
            if (engine.unreadable-- > 0) throw new Error("synthèses rangées illisibles.");
            return engine.initial;
          },
          digestModels: held(engine.models),
          digestPreview: held(engine.previews),
          digestConfigure: held(engine.configures),
          digestDisable: held(engine.disables),
          digestRequestKey: held(engine.requests),
          digestRoomInclude: held(engine.includes),
          digestRoomDismiss: held(engine.dismisses),
          iterionState: async () => engine.iterion,
          iterionInstall: held(engine.installs),
        } as Record<string, unknown>,
        { get: (target, name: string) => (name in target ? target[name] : async () => undefined) },
      ) as unknown as Backend,
  };
});

const store = await import("../lib/store");
// Comme dans l'app : la fenêtre est dessinée par `Modals`, tant que `modal === "digest"`.
const { Modals } = await import("./Dialogs");
const { NO_CONFIRMED_KEY, NO_DIGEST } = await import("../lib/digest");
const { NO_ANSWERS } = await import("../lib/digest-brief");

const URL_A = "https://modeles.exemple.fr/v1";
const URL_B = "https://autre-service.exemple.com/v1";

/** Les canaux du faux compte : deux d'équipe lisibles, un message direct, un ouvert aux externes. */
const chan = (id: string, name: string, kind: Channel["kind"], external = false): Channel =>
  ({
    id,
    teamIds: [],
    name,
    avatar: null,
    kind,
    peer: null,
    external,
    encrypted: true,
    topic: "",
    memberCount: 2,
    unread: false,
    mentions: 0,
    unreadThreads: [],
    favourite: false,
    lowPriority: false,
    notify: null,
    invited: false,
    order: 0,
    section: null,
    aliases: [],
  }) as unknown as Channel;
const CHANNELS: Channel[] = [
  chan("!a:exemple.org", "canal-alpha", "team"),
  chan("!b:exemple.org", "canal-beta", "team"),
  chan("!d:exemple.org", "Personne Fictive", "dm"),
  chan("!x:exemple.org", "canal-externe", "team", true),
];
const JOINED: DigestState["joinedRooms"] = [
  { roomId: "!a:exemple.org", exclusion: null },
  { roomId: "!b:exemple.org", exclusion: null },
  { roomId: "!d:exemple.org", exclusion: "direct" },
  { roomId: "!x:exemple.org", exclusion: "external" },
];

const CONFIG: DigestConfig = {
  service: { baseUrl: URL_A, model: "modele", effort: null },
  scope: { kind: "selected", rooms: ["!a:exemple.org"] },
  brief: "Ma consigne.",
  answers: NO_ANSWERS,
  schedule: { kind: "manual" },
  banner: false,
};
/** Activée, une clé confirmée pour A. */
const ENABLED: DigestState = { ...NO_DIGEST, userId: "@moi:exemple.org", available: true, enabled: true, hasKey: true, config: CONFIG, joinedRooms: JOINED };
const OFFERED: DigestState = { ...NO_DIGEST, userId: "@moi:exemple.org", available: true, joinedRooms: JOINED };
const INSTALLED: Engine = { supported: true, version: "1.0.0", size: 96_000_000, installed: true };
const ABSENT: Engine = { ...INSTALLED, installed: false };

/**
 * Comme dans l'app, la fenêtre de la Synthèse est dessinée par `Modals` tant que `modal` vaut
 * « digest ». Les autres fenêtres ne sont pas dessinées ici : le faux moteur n'a pas de quoi les
 * remplir. Ce qu'elles doivent montrer se lit dans le magasin.
 */
function DigestWindowOnly() {
  const modal = store.useStore((s) => s.modal);
  return modal === "digest" ? <Modals /> : null;
}

let host: HTMLDivElement;
let root: Root;
/**
 * Les minuteries lancées pendant un essai, dans les deux `describe` comme dans ceux à venir :
 * chacune est arrêtée à la fin de l'essai (#1743). Un message réécrit 100 ms plus tard
 * (`notify`, `announce`) tomberait sinon dans l'essai suivant, ou après la fin du fichier, la
 * fenêtre de jsdom déjà démontée (« window is not defined », sur la CI de #1736).
 */
let timers: number[] = [];
let timerSpy: MockInstance;

beforeEach(() => {
  timers = [];
  const real = window.setTimeout.bind(window);
  timerSpy = vi.spyOn(window, "setTimeout").mockImplementation(((handler: TimerHandler, ms?: number, ...rest: unknown[]) => {
    const id = real(handler, ms, ...rest);
    timers.push(id);
    return id;
  }) as typeof window.setTimeout);
});
// Crochet du fichier : après ceux de chaque `describe` (démontage, déconnexion), il arrête aussi ce qu'ils lanceraient.
afterEach(() => {
  for (const id of timers) window.clearTimeout(id);
  timerSpy.mockRestore();
});

const flush = () => act(async () => {});

function field(label: string): HTMLInputElement {
  const node = [...document.querySelectorAll("label")].find((l) => l.textContent?.trim() === label);
  if (!node) throw new Error(`pas de champ « ${label} »`);
  const input = document.getElementById(node.htmlFor);
  if (!(input instanceof HTMLInputElement)) throw new Error(`« ${label} » n'est pas un champ`);
  return input;
}

const buttonOrNull = (name: string): HTMLButtonElement | null =>
  [...document.querySelectorAll("button")].find((b) => b.textContent?.trim() === name) ?? null;

function button(name: string): HTMLButtonElement {
  const found = buttonOrNull(name);
  if (!found) throw new Error(`pas de bouton « ${name} »`);
  return found;
}

/** Une frappe, comme la ferait l'agent : React reçoit l'événement `input`. */
async function type(input: HTMLInputElement, value: string) {
  await act(async () => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")?.set?.call(input, value);
    input.dispatchEvent(new Event("input", { bubbles: true }));
  });
}

async function click(target: HTMLElement) {
  await act(async () => target.click());
}

async function start(initial: DigestState, iterion: Engine = INSTALLED) {
  engine.initial = initial;
  engine.iterion = iterion;
  await store.enterDemo();
  // Les canaux de la barre latérale : la fenêtre en tire les noms, le moteur dit lesquels se lisent.
  await act(async () => store.setState({ channels: CHANNELS }));
  host = document.createElement("div");
  document.body.append(host);
  root = createRoot(host);
  await act(async () => root.render(<DigestWindowOnly />));
  await act(async () => store.openDigestSetup());
  await act(async () => store.setState({ toast: null }));
  await flush();
}

const says = (text: string) => document.body.textContent?.includes(text) ?? false;
/** Tout ce que la page a envoyé au moteur, arguments compris. */
const sent = () => ({
  models: engine.models.map((call) => call.args),
  previews: engine.previews.map((call) => call.args),
  configures: engine.configures.map((call) => call.args),
});

/** L'assistant, consentement donné, à l'étape du service. */
async function startWizard() {
  await start(OFFERED);
  await act(async () => store.editDigestDraft({ consent: true, step: 1, rooms: ["!a:exemple.org"] }));
}
const goTo = (step: number) => act(async () => store.editDigestDraft({ step }));
const escape = () => act(async () => void document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true })));
const checkbox = (name: string): HTMLInputElement => {
  const label = [...document.querySelectorAll("label")].find((l) => l.textContent?.trim() === name);
  const input = label?.querySelector("input");
  if (!(input instanceof HTMLInputElement)) throw new Error(`pas de case « ${name} »`);
  return input;
};
const passwordFields = () => document.querySelectorAll('input[type="password"]').length;

describe("la fenêtre de la Synthèse sans clé (#1023)", () => {
  beforeEach(() => {
    (globalThis as unknown as { IS_REACT_ACT_ENVIRONMENT: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
    for (const list of [engine.models, engine.previews, engine.configures, engine.disables, engine.requests, engine.includes, engine.dismisses, engine.installs]) {
      list.length = 0;
    }
    engine.unreadable = 0;
  });

  afterEach(async () => {
    await act(async () => root.unmount());
    host.remove();
    await act(async () => engine.events?.session({ kind: "loggedOut", error: null }));
  });

  // ------------------------------------------------------------------ aucune clé dans la page

  it("ni l'assistant ni les réglages n'ont de champ de clé, à aucune étape", async () => {
    await startWizard();
    for (let step = 0; step < 6; step++) {
      await goTo(step);
      expect(passwordFields()).toBe(0);
      expect(() => field("Clé du service")).toThrow();
    }
    await act(async () => root.unmount());
    host.remove();
    await act(async () => engine.events?.session({ kind: "loggedOut", error: null }));
    await start(ENABLED);
    expect(passwordFields()).toBe(0);
    expect(() => field("Clé du service")).toThrow();
  });

  it("l'assistant : la clé se saisit après « Activer », dans une fenêtre à part ; « Vérifier » n'y est pas", async () => {
    await startWizard();
    expect(says("La clé du service ne se saisit pas ici")).toBe(true);
    expect(buttonOrNull("Vérifier")).toBeNull();
    expect(buttonOrNull("Saisir la clé…")).toBeNull();
  });

  it("l'assistant, « Activer » : les réglages partent sans clé, en un seul argument", async () => {
    await startWizard();
    await type(field("Adresse du service"), URL_A);
    await act(async () => store.editDigestDraft({ model: "modele", step: 5 }));
    await click(button("Activer"));
    expect(engine.configures).toHaveLength(1);
    expect(engine.configures[0].args).toHaveLength(1);
    const [config] = engine.configures[0].args as [DigestConfig];
    expect(config.service).toEqual({ baseUrl: URL_A, model: "modele", effort: null });
    expect(JSON.stringify(engine.configures[0].args)).not.toMatch(/key|cle|clé/i);
  });

  it("réglages, clé confirmée : « Changer la clé… » demande la fenêtre au moteur, sans argument", async () => {
    await start(ENABLED);
    expect(says("Une clé est confirmée pour cette adresse.")).toBe(true);
    await click(button("Changer la clé…"));
    expect(engine.requests).toHaveLength(1);
    expect(engine.requests[0].args).toEqual([]);
    await act(async () => engine.requests[0].resolve({ ...ENABLED, pendingAddress: URL_A, hasKey: false }));
    await flush();
    expect(says("Confirmez l’adresse et saisissez la clé dans la fenêtre qui s’est ouverte.")).toBe(true);
    expect(buttonOrNull("Rouvrir la fenêtre de confirmation")).not.toBeNull();
    expect(buttonOrNull("Changer la clé…")).toBeNull();
  });

  it("réglages sans clé confirmée : « Saisir la clé… » demande la fenêtre ; « Vérifier » et « Essayer » sont inactifs, avec leur raison", async () => {
    await start({ ...ENABLED, hasKey: false });
    expect(says("Aucune clé n’est confirmée pour cette adresse")).toBe(true);
    expect(button("Vérifier").disabled).toBe(true);
    expect(button("Essayer").disabled).toBe(true);
    expect(says("«\u00a0Saisir la clé…\u00a0» ouvre la fenêtre où la saisir.")).toBe(true);
    await click(button("Saisir la clé…"));
    expect(engine.requests.map((call) => call.args)).toEqual([[]]);
    expect(sent()).toEqual({ models: [], previews: [], configures: [] });
  });

  it("réglages, adresse en attente : « Vérifier » et « Essayer » attendent la confirmation", async () => {
    await start({ ...ENABLED, hasKey: false, pendingAddress: URL_A });
    expect(says("Confirmez l’adresse et saisissez la clé dans la fenêtre qui s’est ouverte.")).toBe(true);
    expect(button("Vérifier").disabled).toBe(true);
    expect(button("Essayer").disabled).toBe(true);
    await click(button("Rouvrir la fenêtre de confirmation"));
    expect(engine.requests).toHaveLength(1);
  });

  it("réglages, une autre adresse saisie : la fenêtre s'ouvrira à l'enregistrement, et rien ne part au service d'ici là", async () => {
    await start(ENABLED);
    await type(field("Adresse du service"), URL_B);
    expect(says("Une autre adresse\u00a0: à l’enregistrement, une fenêtre à part s’ouvrira")).toBe(true);
    expect(buttonOrNull("Changer la clé…")).toBeNull();
    expect(button("Vérifier").disabled).toBe(true);
    expect(button("Essayer").disabled).toBe(true);
    expect(says("Cette adresse n’est pas encore enregistrée")).toBe(true);
    // La même adresse écrite autrement n'en est pas une autre.
    await type(field("Adresse du service"), `${URL_A}/`);
    expect(button("Vérifier").disabled).toBe(false);
    expect(buttonOrNull("Changer la clé…")).not.toBeNull();
  });

  it("réglages, clé confirmée : « Vérifier » (l'adresse et le modèle) et « Essayer » partent sans clé", async () => {
    await start(ENABLED);
    await click(button("Vérifier"));
    await click(button("Essayer"));
    expect(sent().models).toEqual([[URL_A, "modele"]]);
    expect(sent().previews).toHaveLength(1);
    expect(sent().previews[0]).toHaveLength(1);
  });

  for (const [what, list, act_] of [
    ["« Vérifier »", "models", "Vérifier"],
    ["« Essayer »", "previews", "Essayer"],
  ] as const) {
    it(`${what} refusé faute de clé confirmée : la fenêtre propose « Saisir la clé… »`, async () => {
      await start(ENABLED);
      expect(buttonOrNull("Saisir la clé…")).toBeNull();
      await click(button(act_));
      await act(async () => engine[list][0].reject(new Error(NO_CONFIRMED_KEY)));
      await flush();
      expect(says(NO_CONFIRMED_KEY)).toBe(true);
      await click(button("Saisir la clé…"));
      expect(engine.requests.map((call) => call.args)).toEqual([[]]);
    });
  }

  it("un autre refus de « Vérifier » ne propose pas de saisir la clé", async () => {
    await start(ENABLED);
    await click(button("Vérifier"));
    await act(async () => engine.models[0].reject(new Error("le service ne répond pas.")));
    await flush();
    expect(says("le service ne répond pas.")).toBe(true);
    expect(buttonOrNull("Saisir la clé…")).toBeNull();
  });

  it("une synthèse d'essai au titre « Synthèse », un seul point, lot tronquée, se dessine", async () => {
    await start(ENABLED);
    await click(button("Essayer"));
    const entry: DigestEntry = {
      id: "essai",
      ts: Date.now(),
      title: "Synthèse",
      items: [{ title: "Un point", summary: "Résumé.", importance: "info", sources: [] }],
      from: Date.now() - 3_600_000,
      to: Date.now(),
      rooms: 1,
      messages: 3,
      truncated: true,
    };
    await act(async () => engine.previews[0].resolve(entry));
    await flush();
    const titles = [...document.querySelectorAll("article h2")].map((h) => h.textContent);
    expect(titles).toEqual(["Synthèse"]);
    expect(says("Un point")).toBe(true);
    expect(says("des messages sont restés hors de la synthèse")).toBe(true);
  });

  // ------------------------------------------------------------------ les canaux

  it("la liste ne propose que les canaux que le moteur dit lisibles, et dit ce qu'elle ne propose pas", async () => {
    await startWizard();
    await goTo(2);
    expect(says("canal-alpha")).toBe(true);
    expect(says("canal-beta")).toBe(true);
    expect(says("Personne Fictive")).toBe(false);
    expect(says("canal-externe")).toBe(false);
    expect(says("Non proposés, la synthèse ne les lit pas\u00a0: 1 message direct, 1 salon ouvert aux externes.")).toBe(true);
    await click(button("Tout cocher"));
    expect(store.getState().digestSetup?.draft.rooms).toEqual(["!a:exemple.org", "!b:exemple.org"]);
    expect(checkbox("#canal-beta").checked).toBe(true);
  });

  it("aucun texte du « Tous » d'avant : ni conversations privées, ni canaux à venir qui partiraient d'eux-mêmes", async () => {
    await startWizard();
    await goTo(2);
    await act(async () => store.editDigestDraft({ scope: "all" }));
    for (const gone of [
      "et mes conversations privées",
      "y compris ceux que je rejoindrai",
      "Les messages de tout canal rejoint plus tard partiront aussi",
    ]) {
      expect(says(gone)).toBe(false);
    }
    expect(says("Tous les canaux que la synthèse peut lire")).toBe(true);
    expect(says("2 canaux aujourd’hui")).toBe(true);
    expect(says("Un canal que vous quittez sort des réglages.")).toBe(true);
  });

  it("réglages : les canaux des réglages que la synthèse ne lit pas sont dits, avec leur raison", async () => {
    await start({
      ...ENABLED,
      config: { ...CONFIG, scope: { kind: "selected", rooms: ["!a:exemple.org", "!d:exemple.org", "!x:exemple.org"] } },
      excludedRooms: [
        { roomId: "!d:exemple.org", reason: "direct" },
        { roomId: "!x:exemple.org", reason: "external" },
      ],
    });
    expect(says("Canaux des réglages que la synthèse ne lit pas")).toBe(true);
    const items = [...document.querySelectorAll("li")].map((li) => li.textContent);
    expect(items).toContain("Personne Fictive\u00a0: message direct, jamais lu");
    expect(items).toContain("#canal-externe\u00a0: ouvert aux externes, jamais lu");
    // Sortis du brouillon à l'ouverture, ils ne comptent pas comme un changement de l'agent.
    expect(store.getState().digestSetup?.draft.rooms).toEqual(["!a:exemple.org"]);
  });

  it("réglages « Tous » : le nombre de canaux lus, et les canaux rejoints depuis s'ajoutent par le moteur, un choix à la fois", async () => {
    await start({
      ...ENABLED,
      config: { ...CONFIG, scope: { kind: "all", rooms: ["!a:exemple.org"], dismissed: [] } },
      pendingRooms: ["!b:exemple.org"],
    });
    expect(says("1 canal lu.")).toBe(true);
    expect(says("Canaux rejoints depuis, à confirmer")).toBe(true);
    const add = document.querySelector<HTMLButtonElement>('button[aria-label="Ajouter #canal-beta"]');
    const drop = document.querySelector<HTMLButtonElement>('button[aria-label="Écarter #canal-beta"]');
    expect(add && drop).toBeTruthy();
    await click(add as HTMLButtonElement);
    // Le choix en vol : la rangée est inerte, « Écarter » ne part pas.
    await click(drop as HTMLButtonElement);
    expect(engine.includes.map((call) => call.args)).toEqual([["!b:exemple.org"]]);
    expect(engine.dismisses).toHaveLength(0);
    // Ce que le moteur rend entre en mémoire : le compte suit, la rangée reste à sa place, rangée.
    await act(async () =>
      engine.includes[0].resolve({
        ...ENABLED,
        config: { ...CONFIG, scope: { kind: "all", rooms: ["!a:exemple.org", "!b:exemple.org"], dismissed: [] } },
        pendingRooms: [],
      }),
    );
    await flush();
    expect(says("2 canaux lus.")).toBe(true);
    const doneButton = document.querySelector<HTMLButtonElement>('button[aria-label="#canal-beta ajouté aux canaux lus"]');
    expect(doneButton?.getAttribute("aria-disabled")).toBe("true");
    // L'autre bouton reste à sa place, inerte : rien ne disparaît sous le focus ni sous le pointeur.
    const other = document.querySelector<HTMLButtonElement>('button[aria-label="Écarter #canal-beta"]') as HTMLButtonElement;
    expect(other.getAttribute("aria-disabled")).toBe("true");
    await click(other);
    expect(engine.dismisses).toHaveLength(0);
  });

  // ------------------------------------------------------------------ une fenêtre ordinaire

  const message = { id: "m1", eventId: "$m1", sender: "@a:exemple.org", senderName: "A", body: "texte", ts: 1, attachment: { kind: "image", name: "a.png" } } as never;
  type State = ReturnType<typeof store.getState>;
  /**
   * Chaque fenêtre d'Alpaga, demandée pendant que celle de la Synthèse est ouverte : la demande,
   * et ce que la nouvelle fenêtre doit montrer. Le type fait la liste : une fenêtre ajoutée à
   * `Modal` sans sa ligne ici ne compile plus.
   */
  const EVERY_WINDOW: Record<Exclude<Modal, null | "digest">, [ask: () => void, shown?: (s: State) => unknown]> = {
    switcher: [() => store.openModal("switcher")],
    browse: [() => store.openModal("browse")],
    create: [() => store.openModal("create")],
    invite: [() => store.openModal("invite", "r"), (s) => s.modalRoom],
    settings: [() => store.openModal("settings", "r"), (s) => s.modalRoom],
    notifications: [() => store.openModal("notifications")],
    "channel-notifications": [() => store.openModal("channel-notifications", "r"), (s) => s.modalRoom],
    appearance: [() => store.openModal("appearance")],
    account: [() => store.openModal("account")],
    "new-message": [() => store.openModal("new-message")],
    "new-section": [() => store.openModal("new-section", "r"), (s) => s.modalRoom],
    "rename-section": [() => store.openModal("rename-section", "s"), (s) => s.modalRoom],
    "delete-section": [() => store.openModal("delete-section", "s"), (s) => s.modalRoom],
    visio: [() => store.openModal("visio", "r"), (s) => s.modalRoom],
    bookmark: [() => store.openModal("bookmark", "r"), (s) => s.modalRoom],
    "delete-message": [() => store.askDelete("r", null, message), (s) => s.deleting],
    "notify-room": [
      () => store.setState({ roomNotice: { roomId: "r", threadRoot: null, body: "@room", count: 20 }, modal: "notify-room" }),
      (s) => s.roomNotice,
    ],
    "poll-create": [() => store.openModal("poll-create", "r"), (s) => s.modalRoom],
    shortcuts: [() => store.openModal("shortcuts")],
    welcome: [() => store.openModal("welcome")],
    "forward-message": [() => store.askForward("r", null, message), (s) => s.forwarding],
    "report-message": [() => store.askReport("r", message), (s) => s.reporting],
    "leave-channel": [() => store.openModal("leave-channel", "r"), (s) => s.modalRoom],
    "ignore-person": [() => store.askIgnore({ userId: "@a:exemple.org", name: "A" }), (s) => s.ignoring],
    "mark-all-read": [() => store.openModal("mark-all-read", "t"), (s) => s.modalRoom],
    "uncleaned-files": [
      () => store.setState({ uncleaned: { names: ["photo.dng"] }, modal: "uncleaned-files", modalRoom: null }),
      (s) => s.uncleaned,
    ],
    about: [() => store.openModal("about")],
    "error-reports": [() => store.openModal("error-reports")],
    remind: [() => store.askReminder("r", null, message), (s) => s.remindTarget],
    "send-later": [
      () => {
        store.setDraft(store.tlKey("r", null), "Bonjour");
        store.askSendLater("r", null);
      },
      (s) => s.laterTarget,
    ],
    "send-again": [
      () =>
        store.sendScheduledNow({
          key: "p1",
          roomId: "r",
          roomName: "#atlas",
          threadRoot: null,
          text: "Bonjour",
          html: null,
          markdown: "Bonjour",
          mentions: null,
          reply: null,
          at: 1,
          fate: "doubtful",
          reason: null,
          roomConfirmed: false,
          asksRoom: false,
        }),
    ],
    logout: [
      () => {
        store.setState({ scheduled: [{ key: "p1" }] as State["scheduled"] });
        store.askLogout();
      },
    ],
    "do-not-disturb": [() => store.openModal("do-not-disturb")],
    viewer: [() => store.openViewer(message), (s) => s.viewing],
    "message-versions": [() => store.askVersions("r", message), (s) => s.versionsOf],
    "message-readers": [() => store.askReaders("r", null, message), (s) => s.readersOf],
    "incoming-share": [() => store.openModal("incoming-share")],
    "team-invite": [() => store.openModal("team-invite", "r"), (s) => s.modalRoom],
    "release-notes": [() => store.openModal("release-notes")],
    "go-to-date": [() => store.openModal("go-to-date", "r"), (s) => s.modalRoom],
    "call-question": [() => store.openModal("call-question", "r"), (s) => s.modalRoom],
  };
  const LOST = "Les réglages de la Synthèse se sont fermés\u00a0: vos changements n’ont pas été enregistrés.";

  /** Les réglages ouverts, le modèle changé sans être enregistré. */
  async function settingsChanged() {
    await start(ENABLED);
    await act(async () => store.editDigestDraft({ model: "modele-2" }));
  }

  for (const [modal, [ask, shown]] of Object.entries(EVERY_WINDOW) as [string, (typeof EVERY_WINDOW)[keyof typeof EVERY_WINDOW]][]) {
    it(`les réglages ouverts, un changement non enregistré, « ${modal} » demandée : elle remplace la fenêtre, avec ce qu'elle montre, et c'est dit`, async () => {
      await settingsChanged();
      await act(async () => ask());
      const state = store.getState();
      expect(state.modal).toBe(modal);
      if (shown) expect(shown(state)).toBeTruthy();
      expect(state.toast).toBe(LOST);
      expect(sent()).toEqual({ models: [], previews: [], configures: [] });
      await act(async () => store.setState({ modal: null, modalRoom: null, uncleaned: null }));
    });
  }

  it("l'assistant, des réponses saisies, remplacé par un canal : il se ferme sans rien dire perdu, et rouvert retrouve ses réponses", async () => {
    await startWizard();
    await type(field("Adresse du service"), URL_B);
    await act(async () => store.setState({ modal: null, modalRoom: null, view: "channel", channelId: "r" }));
    expect(store.getState()).toMatchObject({ modal: null, channelId: "r", toast: null });
    await act(async () => store.openDigestSetup());
    expect(field("Adresse du service").value).toBe(URL_B);
  });

  it("fermée par l'agent, question tranchée, ou sans rien de changé : aucun message", async () => {
    await settingsChanged();
    await click(button("Annuler"));
    await click(button("Fermer sans enregistrer"));
    expect(store.getState()).toMatchObject({ modal: null, toast: null });

    await act(async () => store.openDigestSetup());
    await act(async () => store.openModal("about"));
    expect(store.getState()).toMatchObject({ modal: "about", toast: null });
    await act(async () => store.closeModal());
  });

  it("la fenêtre démontée alors que `modal` reste « digest » (la Synthèse devenue illisible) : sa question part avec elle, un raccourci passe", async () => {
    await settingsChanged();
    await act(async () => store.setState({ digestUnreadable: "synthèses rangées illisibles." }));
    expect(store.getState().modal).toBe("digest");
    expect(says("Le moteur ne peut pas lire la Synthèse")).toBe(true);
    let asked = true;
    await act(async () => {
      asked = store.digestAsksBeforeLeaving();
    });
    expect(asked).toBe(false);
  });

  // ------------------------------------------------ ce que la fenêtre dit perdre, elle l'a reçu

  it("la Synthèse activée mais illisible au lancement, « Réessayer » aboutit : rien n'a été saisi, rien n'est dit perdu", async () => {
    engine.unreadable = 1;
    await start(ENABLED);
    await flush();
    expect(store.getState().digestUnreadable).not.toBeNull();
    expect(says("Le moteur ne peut pas lire la Synthèse")).toBe(true);
    await click(button("Réessayer"));
    await flush();
    await flush();
    expect(store.getState().digestUnreadable).toBeNull();
    expect(store.getState().digestSetup?.kind).toBe("settings");
    expect(store.getState().toast).toBeNull();
  });

  // ------------------------------------------------------------------ le modèle (#1670)

  const offer = (suggested: string | null = null) => ({
    models: [
      { id: "mistral-large", tools: null },
      { id: "deepseek-v3.2", tools: true },
      { id: "deepseek-v4-pro", tools: true },
      { id: "modele-ancien", tools: false },
    ],
    suggested,
  });
  const using = (model: string): DigestState => ({ ...ENABLED, config: { ...CONFIG, service: { ...CONFIG.service, model } } });
  const options = () => [...document.querySelectorAll('[role="option"]')].map((option) => option.firstChild?.textContent);
  /** « Vérifier », et la réponse du service. */
  async function check(suggested: string | null = null) {
    await click(button("Vérifier"));
    await act(async () => engine.models[engine.models.length - 1].resolve(offer(suggested)));
    await flush();
  }

  it("l'assistant ne demande pas de modèle : il dit quand et comment il sera choisi, et l'étape se quitte sans lui", async () => {
    await startWizard();
    expect(() => field("Modèle")).toThrow();
    expect(says("Choisi à la confirmation de la clé\u00a0: le modèle DeepSeek le plus récent du service. Il se change ensuite dans les réglages.")).toBe(true);
    expect(button("Suivant").disabled).toBe(true);
    await type(field("Adresse du service"), URL_A);
    expect(button("Suivant").disabled).toBe(false);
  });

  it("réglages, une autre adresse : le modèle de la première n'est pas envoyé ; revenue, il revient", async () => {
    await start(ENABLED);
    expect(field("Modèle").value).toBe("modele");
    await type(field("Adresse du service"), URL_B);
    expect(field("Modèle").value).toBe("");
    expect(field("Modèle").placeholder).toBe("Choisi à la confirmation de la clé");
    expect(says("Vous pouvez aussi en saisir un.")).toBe(true);
    await type(field("Adresse du service"), URL_A);
    expect(field("Modèle").value).toBe("modele");
    expect(field("Modèle").placeholder).toBe("");
    await type(field("Adresse du service"), URL_B);
    await click(button("Enregistrer"));
    expect(sent().configures[0]).toMatchObject([{ service: { baseUrl: URL_B, model: "" } }]);
  });

  it("réglages, clé confirmée sans modèle : « Enregistrer » et « Essayer » l'attendent, et le disent", async () => {
    await start(using(""));
    expect(button("Enregistrer").disabled).toBe(true);
    expect(button("Essayer").disabled).toBe(true);
    expect(says("Choisissez ou saisissez un modèle.")).toBe(true);
    // Dit aussi sous le champ : l'avis, en bas des réglages, est hors de l'écran.
    expect(says("Aucun modèle n’est choisi. «\u00a0Vérifier\u00a0» demande au service les modèles qu’il propose.")).toBe(true);
    await check();
    expect(says("Aucun modèle n’est choisi. 4 modèles proposés par le service.")).toBe(true);
    await type(field("Modèle"), "modele-saisi");
    expect(button("Enregistrer").disabled).toBe(false);
    expect(button("Essayer").disabled).toBe(false);
  });

  it("« Vérifier » : la liste se cherche et se choisit dans le champ ; ce que le service dit inadapté est signalé", async () => {
    await start(ENABLED);
    expect(field("Modèle").getAttribute("role")).toBeNull();
    await check();
    expect(field("Modèle").getAttribute("role")).toBe("combobox");
    expect(says("4 modèles proposés par le service.")).toBe(true);
    expect(options()).toEqual([]);
    await click(field("Modèle"));
    expect(options()).toEqual(["mistral-large", "deepseek-v3.2", "deepseek-v4-pro", "modele-ancien"]);
    await type(field("Modèle"), "ancien");
    expect(options()).toEqual(["modele-ancien"]);
    expect(says("ne convient pas, d’après le service")).toBe(true);
    await click(document.querySelector<HTMLElement>('[role="option"]')!);
    expect(field("Modèle").value).toBe("modele-ancien");
    expect(options()).toEqual([]);
    expect(says("D’après le service, ce modèle ne convient pas à la Synthèse")).toBe(true);
    // Signalé, pas interdit.
    expect(button("Enregistrer").disabled).toBe(false);
  });

  it("un bout de nom laissé dans le champ n'est pas un modèle du service : l'écran le dit", async () => {
    await start(using("deepseek-v3.2"));
    await check();
    expect(says("4 modèles proposés par le service. Tapez pour chercher, ou saisissez un autre nom.")).toBe(true);
    await type(field("Modèle"), "deep");
    expect(options()).toHaveLength(2);
    expect(says("4 modèles proposés par le service. «\u00a0deep\u00a0» n’en fait pas partie\u00a0: il sera demandé tel quel.")).toBe(true);
    await type(field("Modèle"), "");
    expect(says("n’en fait pas partie")).toBe(false);
  });

  it("l'assistant resté ouvert, la clé confirmée sans modèle : « Activer » attend le modèle, et dit où le choisir", async () => {
    await startWizard();
    await type(field("Adresse du service"), URL_A);
    await goTo(5);
    await click(button("Activer"));
    // Une saisie pendant la demande garde l'assistant ouvert.
    await act(async () => store.editDigestDraft({ schedule: { kind: "every", hours: 2 } }));
    const waiting: DigestState = { ...using(""), hasKey: false, pendingAddress: URL_A };
    await act(async () => engine.configures[0].resolve(waiting));
    await flush();
    expect(button("Activer").disabled).toBe(false);
    await act(async () => engine.events?.digest(using("")));
    expect(store.getState().toast).toMatch(/^Aucun modèle n’est choisi/);
    expect(sent().models).toEqual([]);
    expect(button("Activer").disabled).toBe(true);
    expect(says("Choisissez ou saisissez un modèle. Revenez à l’étape 2, «\u00a0Le service\u00a0».")).toBe(true);
    await goTo(1);
    await type(field("Modèle"), "mistral-large");
    await goTo(5);
    expect(button("Activer").disabled).toBe(false);
  });

  it("la liste au clavier : l'option désignée est amenée à l'écran ; une frappe la libère, et Entrée garde alors le nom tapé", async () => {
    const seen: (string | null | undefined)[] = [];
    // jsdom ne déroule rien : l'essai note ce que le champ demande d'amener à l'écran.
    Element.prototype.scrollIntoView = function (this: Element) {
      seen.push(this.firstChild?.textContent);
    };
    const press = (key: string) =>
      act(async () => void field("Modèle").dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true })));
    const designated = () => document.querySelector('[role="option"][aria-selected="true"]')?.firstChild?.textContent ?? null;
    try {
      await start(using(""));
      await check();
      await press("ArrowDown");
      await press("ArrowDown");
      expect(designated()).toBe("deepseek-v3.2");
      expect(seen).toEqual(["mistral-large", "deepseek-v3.2"]);
      seen.length = 0;
      await type(field("Modèle"), "deep");
      expect(options()).toEqual(["deepseek-v3.2", "deepseek-v4-pro"]);
      expect(designated()).toBeNull();
      // Rien n'est désigné : la liste elle-même est amenée à l'écran.
      expect(seen).toHaveLength(1);
      await press("Enter");
      expect(field("Modèle").value).toBe("deep");
      expect(options()).toEqual([]);
      // Rouverte sans rien taper, elle montre tout de nouveau.
      await click(field("Modèle"));
      expect(options()).toHaveLength(4);
    } finally {
      Reflect.deleteProperty(Element.prototype, "scrollIntoView");
    }
  });

  it("un clic dans la liste laisse le focus au champ", async () => {
    await start(ENABLED);
    await check();
    await click(field("Modèle"));
    const down = new MouseEvent("mousedown", { bubbles: true, cancelable: true });
    document.querySelector('[role="option"]')!.dispatchEvent(down);
    expect(down.defaultPrevented).toBe(true);
  });

  it("un DeepSeek plus récent est proposé, pas pris ; choisi, il reste à enregistrer, et son bouton reste en place", async () => {
    await start(using("deepseek-v3.2"));
    await check("deepseek-v4-pro");
    expect(field("Modèle").value).toBe("deepseek-v3.2");
    expect(says("Le modèle DeepSeek le plus récent de ce service\u00a0: deepseek-v4-pro.")).toBe(true);
    const take = button("Le choisir");
    await click(take);
    expect(field("Modèle").value).toBe("deepseek-v4-pro");
    expect(take.isConnected && take.textContent).toBe("Choisi");
    expect(take.getAttribute("aria-disabled")).toBe("true");
    expect(sent().configures).toEqual([]);
    await click(button("Enregistrer"));
    expect(sent().configures[0]).toMatchObject([{ service: { model: "deepseek-v4-pro" } }]);
  });

  it("Échap referme la liste des modèles, puis seulement la fenêtre", async () => {
    await start(ENABLED);
    await check();
    await click(field("Modèle"));
    expect(options()).toHaveLength(4);
    await escape();
    expect(options()).toEqual([]);
    expect(store.getState().modal).toBe("digest");
    await escape();
    expect(store.getState().modal).toBeNull();
  });

  it("réglages, modèle changé, « Enregistrer », Échap, rouverts sans rien y taper ; acceptée : seule l'issue est dite", async () => {
    await start(ENABLED);
    await act(async () => store.editDigestDraft({ model: "modele-1" }));
    await click(button("Enregistrer"));
    expect(engine.configures).toHaveLength(1);
    await escape();
    expect(store.getState().modal).toBeNull();
    expect(store.getState().toast).toBeNull();
    await act(async () => store.openDigestSetup());
    expect(field("Modèle").value).toBe("modele");
    await act(async () => engine.configures[0].resolve({ ...ENABLED, config: { ...CONFIG, service: { ...CONFIG.service, model: "modele-1" } } }));
    await flush();
    expect(field("Modèle").value).toBe("modele-1");
    expect(store.getState().toast).toBe("Réglages de la Synthèse enregistrés.");
  });

  it("l'assistant, « Activer » avec une adresse finie par une barre, Échap, rouvert sans rien y taper ; activée : seule l'issue est dite", async () => {
    await startWizard();
    await type(field("Adresse du service"), "https://modeles.exemple.fr/v1/");
    await act(async () => store.editDigestDraft({ model: "modele", step: 5 }));
    await flush();
    await click(button("Activer"));
    expect(engine.configures).toHaveLength(1);
    await escape();
    expect(store.getState().modal).toBeNull();
    await act(async () => store.openDigestSetup());
    await act(async () => store.setState({ toast: null }));
    const [config] = engine.configures[0].args as [DigestConfig];
    await act(async () =>
      engine.configures[0].resolve({ ...ENABLED, config: { ...config, service: { ...config.service, baseUrl: URL_A } } }),
    );
    await flush();
    expect(store.getState().toast).toBe("Synthèse activée.");
  });

  it("rouvert pendant « Activer », une réponse changée, remplacé par un canal : le message ne promet pas de garder la réponse", async () => {
    await startWizard();
    await type(field("Adresse du service"), URL_A);
    await act(async () => store.editDigestDraft({ model: "modele", step: 5 }));
    await flush();
    await click(button("Activer"));
    expect(engine.configures).toHaveLength(1);
    await escape();
    await act(async () => store.openDigestSetup());
    expect(store.getState().digestSetup?.kind).toBe("setup");
    await act(async () => store.editDigestDraft({ answers: { ...NO_ANSWERS, role: "Juriste" }, step: 1 }));
    await act(async () => store.setState({ modal: null, modalRoom: null, view: "channel", channelId: "r" }));
    const [sentConfig] = engine.configures[0].args as [DigestConfig];
    await act(async () => engine.configures[0].resolve({ ...ENABLED, config: sentConfig }));
    await flush();
    const said = store.getState().toast ?? "";
    await act(async () => store.openDigestSetup());
    const kept = store.getState().digestSetup?.draft.answers.role;
    expect(said).toBe(
      "Synthèse activée. L’assistant de la Synthèse s’est fermé\u00a0: ce que vous avez changé depuis le clic n’a pas été pris en compte.",
    );
    expect(kept).toBe("");
  });

  it("« Enregistrer » en vol, réglages rouverts : « Désactiver et effacer » se montre occupé et ne part pas ; la réponse venue, il part", async () => {
    await start(ENABLED);
    await act(async () => store.editDigestDraft({ model: "modele-1" }));
    await click(button("Enregistrer"));
    await escape();
    await act(async () => store.openDigestSetup());
    expect(button("Enregistrer").getAttribute("aria-busy")).toBe("true");
    await click(button("Désactiver et effacer…"));
    expect(button("Désactiver et effacer").getAttribute("aria-busy")).toBe("true");
    await click(button("Désactiver et effacer"));
    expect(engine.disables).toHaveLength(0);
    await act(async () => engine.configures[0].resolve({ ...ENABLED, config: { ...CONFIG, service: { ...CONFIG.service, model: "modele-1" } } }));
    await flush();
    expect(store.getState().digestPending).toBe(false);
    await click(button("Désactiver et effacer…"));
    await click(button("Désactiver et effacer"));
    expect(engine.disables).toHaveLength(1);
  });

  it("un second « Enregistrer » depuis les réglages rouverts attend le premier, puis part de ce qui est rangé ; chaque issue dit vrai", async () => {
    await start(ENABLED);
    await act(async () => store.editDigestDraft({ model: "modele-1" }));
    await click(button("Enregistrer"));
    await escape();
    await act(async () => store.openDigestSetup());
    await act(async () => store.editDigestDraft({ model: "modele-2" }));
    await click(button("Enregistrer"));
    expect(engine.configures).toHaveLength(1);
    await act(async () => engine.configures[0].resolve({ ...ENABLED, config: { ...CONFIG, service: { ...CONFIG.service, model: "modele-1" } } }));
    await flush();
    // Le même texte encore affiché est vidé, puis réécrit 100 ms plus tard : attendre la condition, pas un délai.
    await vi.waitFor(() => expect(store.getState().toast).toMatch(/^Réglages de la Synthèse enregistrés\./));
    // Rebâtie sur ce qui est rangé : la saisie d'avant la réponse est dite perdue, et se refait.
    expect(store.getState().toast).toMatch(/n’a pas été gardé\.$/);
    expect(field("Modèle").value).toBe("modele-1");
    await act(async () => store.editDigestDraft({ model: "modele-2" }));
    await click(button("Enregistrer"));
    expect(engine.configures).toHaveLength(2);
    await act(async () => engine.configures[1].resolve({ ...ENABLED, config: { ...CONFIG, service: { ...CONFIG.service, model: "modele-2" } } }));
    await flush();
    await vi.waitFor(() => expect(store.getState().toast).toBe("Réglages de la Synthèse enregistrés."));
  });

  it("illisible au lancement, puis lisible par l'événement du moteur, fenêtre ouverte, rien saisi ; remplacée : rien n'est dit perdu", async () => {
    engine.unreadable = 1;
    await start(ENABLED);
    await flush();
    expect(says("Le moteur ne peut pas lire la Synthèse")).toBe(true);
    await act(async () => engine.events?.digest(ENABLED));
    await flush();
    expect(store.getState().digestUnreadable).toBeNull();
    await act(async () => store.openModal("about"));
    expect(store.getState().modal).toBe("about");
    expect(store.getState().toast).toBeNull();
  });

  it("l'assistant, une réponse saisie, puis la déconnexion : aucun message ne promet les réponses gardées", async () => {
    await startWizard();
    await act(async () => store.editDigestDraft({ answers: { ...NO_ANSWERS, role: "Juriste" } }));
    await act(async () => store.setState({ toast: null }));
    await act(async () => engine.events?.session({ kind: "loggedOut", error: null }));
    await flush();
    expect(store.getState().toast ?? "").not.toMatch(/vos autres réponses le sont/);
  });

  // ------------------------------------------------------------------ canaux lus, essai

  it("« Tous » rangé : le nombre de « canaux lus » ne compte pas un canal que la synthèse ne lit pas", async () => {
    await start({
      ...ENABLED,
      config: { ...CONFIG, scope: { kind: "all", rooms: ["!a:exemple.org", "!x:exemple.org"], dismissed: [] } },
      excludedRooms: [{ roomId: "!x:exemple.org", reason: "external" }],
    });
    const items = [...document.querySelectorAll("li")].map((li) => li.textContent);
    expect(items).toContain("#canal-externe\u00a0: ouvert aux externes, jamais lu");
    expect(says("1 canal lu.")).toBe(true);
  });

  it("réglages : un canal coché à la règle d'accès pas encore connue reste, quand « Enregistrer » range autre chose", async () => {
    await start({
      ...ENABLED,
      config: { ...CONFIG, scope: { kind: "selected", rooms: ["!a:exemple.org", "!b:exemple.org"] } },
      joinedRooms: JOINED.map((room) => (room.roomId === "!b:exemple.org" ? { ...room, exclusion: "unknownRule" as const } : room)),
      excludedRooms: [{ roomId: "!b:exemple.org", reason: "unknownRule" }],
    });
    const items = [...document.querySelectorAll("li")].map((li) => li.textContent);
    expect(items).toContain("#canal-beta\u00a0: règle d’accès pas encore connue");
    // Rien n'a changé pour l'agent : fermer ne poserait aucune question.
    expect(says("Vos changements ne sont pas enregistrés")).toBe(false);
    await act(async () => store.editDigestDraft({ model: "modele-2" }));
    await click(button("Enregistrer"));
    const [config] = engine.configures[0].args as [DigestConfig];
    expect(config.scope).toEqual({ kind: "selected", rooms: ["!a:exemple.org", "!b:exemple.org"] });
  });

  it("« Essayer » arrêté par un canal ajouté : l'essai n'est pas dit « échoué », la fenêtre dit qu'il a été arrêté", async () => {
    await start({
      ...ENABLED,
      config: { ...CONFIG, scope: { kind: "all", rooms: ["!a:exemple.org"], dismissed: [] } },
      pendingRooms: ["!b:exemple.org"],
    });
    await click(button("Essayer"));
    expect(engine.previews).toHaveLength(1);
    await act(async () => engine.previews[0].reject("La synthèse a été arrêtée."));
    await flush();
    const alerts = [...document.querySelectorAll('[role="alert"]')].map((n) => n.textContent).join(" ");
    expect(alerts).not.toContain("L’essai a échoué");
    expect(says("L’essai a été arrêté\u00a0: ses réglages, sa clé ou ses canaux ont changé.")).toBe(true);
  });

  it("« Ajouter » puis « Écarter » : le geste est dit, la rangée reste à sa place et garde le focus, inerte ; rien ne glisse sous le pointeur", async () => {
    const all = (rooms: string[], dismissed: string[] = []) => ({ ...CONFIG, scope: { kind: "all" as const, rooms, dismissed } });
    await start({ ...ENABLED, config: all(["!a:exemple.org"]), pendingRooms: ["!b:exemple.org", "!c:exemple.org"] });
    const add = document.querySelector<HTMLButtonElement>('button[aria-label="Ajouter #canal-beta"]') as HTMLButtonElement;
    add.focus();
    await click(add);
    await act(async () => engine.includes[0].resolve({ ...ENABLED, config: all(["!a:exemple.org", "!b:exemple.org"]), pendingRooms: ["!c:exemple.org"] }));
    await flush();
    expect([...document.querySelectorAll('[role="status"]')].map((n) => n.textContent)).toContain("#canal-beta ajouté aux canaux lus.");
    // Le même bouton, à la même place : il dit le geste, garde le focus, et ne range plus rien.
    expect(document.activeElement).toBe(add);
    expect(add.getAttribute("aria-label")).toBe("#canal-beta ajouté aux canaux lus");
    expect(add.getAttribute("aria-disabled")).toBe("true");
    // Un second appui (double-clic, Espace) sur ce bouton : rien ne part, la rangée d'après reste à confirmer.
    await click(add);
    expect(engine.includes).toHaveLength(1);
    const next = document.querySelector<HTMLButtonElement>('button[aria-label^="Ajouter "]');
    expect(next?.getAttribute("aria-disabled")).toBeNull();
    // Les rangées restent dans leur ordre : celle rangée d'abord, celle à confirmer ensuite.
    expect([...document.querySelectorAll("fieldset bdi")].map((n) => n.textContent)).toEqual(["#canal-beta", "!c:exemple.org"]);
    const dismiss = document.querySelector<HTMLButtonElement>('button[aria-label^="Écarter !c"]') as HTMLButtonElement;
    dismiss.focus();
    await click(dismiss);
    await act(async () =>
      engine.dismisses[0].resolve({ ...ENABLED, config: all(["!a:exemple.org", "!b:exemple.org"], ["!c:exemple.org"]), pendingRooms: [] }),
    );
    await flush();
    expect([...document.querySelectorAll('[role="status"]')].some((n) => n.textContent?.endsWith(" écarté."))).toBe(true);
    expect(document.activeElement).toBe(dismiss);
    expect(dismiss.textContent).toBe("Écarté");
  });

  it("pendant « Ajouter », un état sans rapport (une synthèse qui démarre) ne déplace pas le focus : il reste sur le bouton cliqué", async () => {
    const all = (rooms: string[]) => ({ ...CONFIG, scope: { kind: "all" as const, rooms, dismissed: [] } });
    await start({ ...ENABLED, config: all(["!a:exemple.org"]), pendingRooms: ["!b:exemple.org", "!c:exemple.org"] });
    // Cliqué à la souris : le bouton a le focus, et disparaît avec sa rangée.
    const add = document.querySelector<HTMLButtonElement>('button[aria-label="Ajouter #canal-beta"]') as HTMLButtonElement;
    add.focus();
    await click(add);
    await act(async () => engine.events?.digest({ ...ENABLED, config: all(["!a:exemple.org"]), pendingRooms: ["!b:exemple.org", "!c:exemple.org"], running: true }));
    await flush();
    const after = { ...ENABLED, config: all(["!a:exemple.org", "!b:exemple.org"]), pendingRooms: ["!c:exemple.org"] };
    await act(async () => engine.events?.digest(after));
    await act(async () => engine.includes[0].resolve(after));
    await flush();
    // Le bouton cliqué, resté à sa place et inerte : pas « Ajouter » de la rangée suivante.
    expect(document.activeElement).toBe(add);
    expect(add.getAttribute("aria-disabled")).toBe("true");
  });

  for (const unrelated of [false, true]) {
    it(`« Ajouter », puis l'agent passe à la consigne pendant la demande${unrelated ? " (un état sans rapport arrive)" : ""} : le focus reste dans la consigne, aucun autre canal n'est à une frappe`, async () => {
      const all = (rooms: string[]) => ({ ...CONFIG, scope: { kind: "all" as const, rooms, dismissed: [] } });
      await start({ ...ENABLED, config: all(["!a:exemple.org"]), pendingRooms: ["!b:exemple.org", "!c:exemple.org"] });
      const add = document.querySelector<HTMLButtonElement>('button[aria-label="Ajouter #canal-beta"]') as HTMLButtonElement;
      add.focus();
      await click(add);
      // Le moteur arrête d'abord la synthèse en cours (jusqu'à 5 s) : l'agent passe à la consigne.
      const brief = document.querySelector("textarea") as HTMLTextAreaElement;
      await act(async () => brief.focus());
      if (unrelated) {
        await act(async () => engine.events?.digest({ ...ENABLED, config: all(["!a:exemple.org"]), pendingRooms: ["!b:exemple.org", "!c:exemple.org"], running: true }));
        await flush();
      }
      const after = { ...ENABLED, config: all(["!a:exemple.org", "!b:exemple.org"]), pendingRooms: ["!c:exemple.org"] };
      await act(async () => engine.events?.digest(after));
      await act(async () => engine.includes[0].resolve(after));
      await flush();
      // La frappe suivante (Espace, Entrée) irait à l'élément qui a le focus.
      expect(document.activeElement).toBe(brief);
    });
  }

  for (const order of ["l'essai d'abord", "« Ajouter » d'abord"] as const) {
    it(`« Ajouter » en vol, la fenêtre rouverte et « Essayer » (${order}) : l'essai ne reste pas « en cours », ni montré sur les anciens canaux`, async () => {
      const all = (rooms: string[]) => ({ ...CONFIG, scope: { kind: "all" as const, rooms, dismissed: [] } });
      await start({ ...ENABLED, config: all(["!a:exemple.org"]), pendingRooms: ["!b:exemple.org"] });
      await click(document.querySelector<HTMLButtonElement>('button[aria-label="Ajouter #canal-beta"]') as HTMLButtonElement);
      // Échap, puis « Synthèse… » de nouveau, pendant que le moteur range le canal.
      await act(async () => store.closeModal());
      await act(async () => store.openDigestSetup());
      await flush();
      await click(button("Essayer"));
      expect(engine.previews).toHaveLength(1);
      const entry: DigestEntry = {
        id: "essai",
        ts: Date.now(),
        title: "Essai",
        items: [{ title: "Un point de l'essai", summary: "Résumé.", importance: "info", sources: [] }],
        from: Date.now() - 3_600_000,
        to: Date.now(),
        rooms: 1,
        messages: 3,
        truncated: false,
      };
      const after = { ...ENABLED, config: all(["!a:exemple.org", "!b:exemple.org"]), pendingRooms: [] };
      if (order === "l'essai d'abord") {
        await act(async () => engine.previews[0].resolve(entry));
        await act(async () => engine.includes[0].resolve(after));
      } else {
        await act(async () => engine.includes[0].resolve(after));
        await act(async () => engine.previews[0].resolve(entry));
      }
      await flush();
      expect(store.getState().digestSetup?.trial).toEqual({ kind: "idle" });
      expect(says("Un point de l'essai")).toBe(false);
    });
  }

  it("« Tous » figé à l'étape des canaux, un canal quitté depuis : l'assistant rouvert ne l'envoie pas", async () => {
    await startWizard();
    await act(async () => store.editDigestDraft({ baseUrl: "https://modeles.exemple.fr/v1", model: "m" }));
    await goTo(2);
    await act(async () => store.editDigestDraft({ scope: "all" }));
    expect(store.getState().digestSetup?.draft.allRooms).toEqual(["!a:exemple.org", "!b:exemple.org"]);
    await goTo(5);
    // canal-beta quitté : ni dans la barre latérale, ni rejoint pour le moteur.
    await act(async () => store.setState({ channels: CHANNELS.filter((c) => c.id !== "!b:exemple.org") }));
    await act(async () => engine.events?.digest({ ...OFFERED, joinedRooms: JOINED.filter((r) => r.roomId !== "!b:exemple.org") }));
    await act(async () => store.closeModal());
    await act(async () => store.openDigestSetup());
    await flush();
    await click(button("Activer"));
    const [config] = engine.configures[0].args as [DigestConfig];
    expect(config.scope).toEqual({ kind: "all", rooms: ["!a:exemple.org"] });
  });

  it("« Ajouter » refusé : le refus est dit près des rangées, tout de suite ; refusé de nouveau, il est de nouveau dit", async () => {
    const all = (rooms: string[]) => ({ ...CONFIG, scope: { kind: "all" as const, rooms, dismissed: [] } });
    await start({ ...ENABLED, config: all(["!a:exemple.org"]), pendingRooms: ["!b:exemple.org"] });
    const refusal = "Canal «\u00a0!b:exemple.org\u00a0» refusé\u00a0: sa règle d'accès n'est pas encore connue. Réessayez dans un instant.";
    const alerts = () => [...document.querySelectorAll('[role="alert"]')].map((n) => n.textContent).filter(Boolean);
    const add = () => document.querySelector<HTMLButtonElement>('button[aria-label="Ajouter #canal-beta"]') as HTMLButtonElement;
    await click(add());
    await act(async () => engine.includes[0].reject(refusal));
    await flush();
    expect(alerts()).toEqual([`#canal-beta non ajouté\u00a0: ${refusal}`]);
    // Le même refus une seconde fois : la ligne s'est vidée au clic, elle change, il est annoncé.
    const seen: (string | null)[] = [];
    const line = document.querySelector('[role="alert"] .row-error')?.parentElement as HTMLElement;
    new MutationObserver(() => seen.push(line.textContent)).observe(line, { childList: true, subtree: true, characterData: true });
    await click(add());
    expect(add().getAttribute("aria-disabled")).toBe("true");
    await act(async () => engine.includes[1].reject(refusal));
    await flush();
    expect(seen[0]).toBe("");
    expect(alerts()).toEqual([`#canal-beta non ajouté\u00a0: ${refusal}`]);
    // Refusé : la rangée attend toujours, et se choisit de nouveau.
    expect(add().getAttribute("aria-disabled")).toBeNull();
  });

  it("le second appui d'un double-clic, tombé sur la rangée d'à côté encore à confirmer, ne la range pas ; le clavier, si", async () => {
    const all = (rooms: string[]) => ({ ...CONFIG, scope: { kind: "all" as const, rooms, dismissed: [] } });
    await start({ ...ENABLED, config: all(["!a:exemple.org"]), pendingRooms: ["!b:exemple.org", "!c:exemple.org"] });
    const next = document.querySelector<HTMLButtonElement>('button[aria-label^="Ajouter !c"]') as HTMLButtonElement;
    // Ce qui arrive quand la rangée a glissé entre les deux appuis : le second (detail 2) sur une autre.
    await act(async () => next.dispatchEvent(new MouseEvent("click", { bubbles: true, detail: 2 })));
    expect(engine.includes).toHaveLength(0);
    // Entrée ou Espace : detail 0, le geste part.
    await act(async () => next.dispatchEvent(new MouseEvent("click", { bubbles: true, detail: 0 })));
    expect(engine.includes.map((call) => call.args)).toEqual([["!c:exemple.org"]]);
  });

  it("« Tous » rangé : la synthèse d'essai montrée s'efface quand « Ajouter » change les canaux lus", async () => {
    await start({
      ...ENABLED,
      config: { ...CONFIG, scope: { kind: "all", rooms: ["!a:exemple.org"], dismissed: [] } },
      pendingRooms: ["!b:exemple.org"],
    });
    await click(button("Essayer"));
    const entry: DigestEntry = {
      id: "essai",
      ts: Date.now(),
      title: "Essai sur canal-alpha seul",
      items: [{ title: "Un point d'alpha", summary: "Résumé.", importance: "info", sources: [] }],
      from: Date.now() - 3_600_000,
      to: Date.now(),
      rooms: 1,
      messages: 3,
      truncated: false,
    };
    await act(async () => engine.previews[0].resolve(entry));
    await flush();
    expect(says("Un point d'alpha")).toBe(true);
    await click(document.querySelector<HTMLButtonElement>('button[aria-label="Ajouter #canal-beta"]') as HTMLButtonElement);
    await act(async () =>
      engine.includes[0].resolve({
        ...ENABLED,
        config: { ...CONFIG, scope: { kind: "all", rooms: ["!a:exemple.org", "!b:exemple.org"], dismissed: [] } },
        pendingRooms: [],
      }),
    );
    await flush();
    expect(says("2 canaux lus.")).toBe(true);
    expect(says("Un point d'alpha")).toBe(false);
  });
  // ------------------------------------------- une demande en vol : la fenêtre rouverte le dit

  it("réglages rouverts pendant « Enregistrer » : l'attente est dite et reliée aux boutons ; la question se renonce ; la réponse venue, plus rien n'est dit", async () => {
    await start(ENABLED);
    await act(async () => store.editDigestDraft({ model: "modele-1" }));
    await click(button("Enregistrer"));
    expect(says("attend la réponse du moteur")).toBe(false);
    await escape();
    await act(async () => store.openDigestSetup());
    expect(says("attend la réponse du moteur")).toBe(true);
    const ids = (button("Enregistrer").getAttribute("aria-describedby") ?? "").split(" ");
    expect(ids.some((id) => document.getElementById(id)?.textContent?.includes("attend la réponse du moteur"))).toBe(true);
    await click(button("Désactiver et effacer…"));
    expect(button("Désactiver et effacer").getAttribute("aria-busy")).toBe("true");
    const q = button("Désactiver et effacer").getAttribute("aria-describedby");
    expect(q && document.getElementById(q)?.textContent).toMatch(/attend la réponse du moteur/);
    await click(button("Annuler"));
    expect(buttonOrNull("Désactiver et effacer")).toBeNull();
    await act(async () => engine.configures[0].resolve({ ...ENABLED, config: { ...CONFIG, service: { ...CONFIG.service, model: "modele-1" } } }));
    await flush();
    expect(says("attend la réponse du moteur")).toBe(false);
    expect(button("Enregistrer").getAttribute("aria-busy")).toBeNull();
  });

  it("l'effacement parti de cette fenêtre : « Annuler » reste sans effet", async () => {
    await start(ENABLED);
    await click(button("Désactiver et effacer…"));
    await click(button("Désactiver et effacer"));
    expect(engine.disables).toHaveLength(1);
    await click(button("Annuler"));
    expect(buttonOrNull("Désactiver et effacer")).not.toBeNull();
    expect(says("attend la réponse du moteur")).toBe(false);
  });

  it("l'assistant rouvert pendant « Activer » : « Activer » se montre occupé, et ne part pas", async () => {
    await startWizard();
    await act(async () => store.editDigestDraft({ baseUrl: URL_A, model: "modele", step: 5 }));
    await click(button("Activer"));
    await escape();
    await act(async () => store.openDigestSetup());
    expect(store.getState().digestSetup?.saving).toBe(false);
    expect(button("Activer").getAttribute("aria-busy")).toBe("true");
    expect(button("Activer").getAttribute("aria-disabled")).toBe("true");
    await click(button("Activer"));
    expect(engine.configures).toHaveLength(1);
  });

  it("illisible, rouverte pendant « Désactiver et effacer » : la question rouverte se montre occupée, et rien ne repart", async () => {
    engine.unreadable = 1;
    await start(ENABLED);
    expect(says("Les données de la Synthèse sont illisibles.")).toBe(true);
    await click(button("Désactiver et effacer…"));
    await click(button("Désactiver et effacer"));
    expect(engine.disables).toHaveLength(1);
    await act(async () => store.closeModal());
    await act(async () => store.openDigestSetup());
    expect(store.getState().digestSetup?.saving).toBe(false);
    await click(button("Désactiver et effacer…"));
    expect(button("Désactiver et effacer").getAttribute("aria-busy")).toBe("true");
    await click(button("Désactiver et effacer"));
    expect(engine.disables).toHaveLength(1);
  });
  // ------------------------------------------- l'effacement : la vue illisible, et la question pendant « Enregistrer »

  // ------------------------------------------- ce qui est en vol : SON effacement, SON enregistrement, celui d'une autre ouverture

  /** La session revient (« prêt ») : la Synthèse se relit. */
  const READY = { kind: "ready", userId: "@moi:exemple.org", displayName: "Moi", avatar: null, verified: true } as const;
  // Échap comme le navigateur : sur l'élément qui a le focus, qui remonte jusqu'au document.
  const escapeOnFocus = () =>
    act(async () => void (document.activeElement ?? document.body).dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true })));

  it("illisible, puis relue pendant SON effacement : la question rouverte garde « Annuler » sans effet et ne dit pas qu'un « Enregistrer » attend", async () => {
    await start(ENABLED);
    await act(async () => store.setState({ digestUnreadable: "synthèses rangées illisibles." }));
    expect(says("Les données de la Synthèse sont illisibles.")).toBe(true);
    await click(button("Désactiver et effacer…"));
    await click(button("Désactiver et effacer"));
    expect(engine.disables).toHaveLength(1);
    // La session revient : la Synthèse se relit, lisible ; l'effacement est toujours en vol.
    await act(async () => engine.events?.session(READY as never));
    await flush();
    expect(store.getState().digestSetup?.saving).toBe(true);
    expect(says("Le service, les canaux lus")).toBe(true);
    await click(button("Désactiver et effacer…"));
    expect(button("Annuler").getAttribute("aria-disabled")).toBe("true");
    expect(button("Désactiver et effacer").getAttribute("aria-busy")).toBe("true");
    expect(says("attend la réponse du moteur")).toBe(false);
    await click(button("Annuler"));
    expect(buttonOrNull("Désactiver et effacer")).not.toBeNull();
  });

  it("« Enregistrer » en vol, puis la Synthèse illisible : dans la vue illisible, la question garde « Annuler » et dit que l'enregistrement attend", async () => {
    await start(ENABLED);
    await act(async () => store.editDigestDraft({ model: "modele-1" }));
    await click(button("Enregistrer"));
    expect(store.getState().digestSetup?.saving).toBe(true);
    engine.unreadable = 1;
    await act(async () => engine.events?.session(READY as never));
    await flush();
    expect(says("Les données de la Synthèse sont illisibles.")).toBe(true);
    await click(button("Désactiver et effacer…"));
    expect(button("Annuler").getAttribute("aria-disabled")).toBeNull();
    expect(button("Désactiver et effacer").getAttribute("aria-busy")).toBe("true");
    const note = button("Désactiver et effacer").getAttribute("aria-describedby");
    expect(note && document.getElementById(note)?.textContent).toMatch(/Enregistrer\u00a0» attend la réponse du moteur/);
    await click(button("Désactiver et effacer"));
    expect(engine.disables).toHaveLength(0);
    await click(button("Annuler"));
    expect(buttonOrNull("Désactiver et effacer")).toBeNull();
  });

  it("réglages rouverts pendant « Désactiver et effacer » d'une autre ouverture : la question dit l'attente, et « Annuler » renonce", async () => {
    await start(ENABLED);
    await click(button("Désactiver et effacer…"));
    await click(button("Désactiver et effacer"));
    expect(engine.disables).toHaveLength(1);
    await act(async () => store.closeModal());
    await act(async () => store.openDigestSetup());
    expect(store.getState().digestSetup?.saving).toBe(false);
    await click(button("Désactiver et effacer…"));
    expect(button("Annuler").getAttribute("aria-disabled")).toBeNull();
    expect(button("Désactiver et effacer").getAttribute("aria-busy")).toBe("true");
    expect(says("Une demande partie d’une autre ouverture")).toBe(true);
    await click(button("Annuler"));
    expect(buttonOrNull("Désactiver et effacer")).toBeNull();
  });

  it("rien en vol, la question ouverte : Échap renonce à la question, sans fermer les réglages", async () => {
    await start(ENABLED);
    await click(button("Désactiver et effacer…"));
    await escapeOnFocus();
    expect(store.getState().modal).toBe("digest");
    expect(buttonOrNull("Désactiver et effacer")).toBeNull();
  });

  it("« Enregistrer » parti de cette fenêtre, la question ouverte : Échap renonce à la question, sans fermer les réglages", async () => {
    await start(ENABLED);
    await act(async () => store.editDigestDraft({ model: "modele-1" }));
    await click(button("Enregistrer"));
    await click(button("Désactiver et effacer…"));
    await escapeOnFocus();
    expect(store.getState().modal).toBe("digest");
    expect(buttonOrNull("Désactiver et effacer")).toBeNull();
  });

  it("vue illisible : Échap renonce à la question sans fermer la fenêtre", async () => {
    engine.unreadable = 1;
    await start(ENABLED);
    expect(says("Les données de la Synthèse sont illisibles.")).toBe(true);
    await click(button("Désactiver et effacer…"));
    await escapeOnFocus();
    expect(buttonOrNull("Désactiver et effacer")).toBeNull();
    expect(store.getState().modal).toBe("digest");
    expect(engine.disables).toHaveLength(0);
  });

  it("l'effacement parti de cette fenêtre : Échap ne renonce pas, son issue sera dite", async () => {
    await start(ENABLED);
    await click(button("Désactiver et effacer…"));
    await click(button("Désactiver et effacer"));
    await escapeOnFocus();
    expect(store.getState().modal).toBeNull();
    await act(async () => engine.disables[0].reject(new Error("écriture : base verrouillée.")));
    expect(store.getState().toast).toMatch(/désactivation a échoué.*base verrouillée/);
  });

  it("un effacement refusé, puis « Enregistrer » parti de cette fenêtre : la question rouverte renonce de nouveau", async () => {
    await start(ENABLED);
    await click(button("Désactiver et effacer…"));
    await click(button("Désactiver et effacer"));
    await act(async () => engine.disables[0].reject(new Error("écriture\u00a0: base verrouillée.")));
    await flush();
    await click(button("Annuler"));
    await act(async () => store.editDigestDraft({ model: "modele-1" }));
    await click(button("Enregistrer"));
    expect(store.getState().digestSetup?.saving).toBe(true);
    await click(button("Désactiver et effacer…"));
    expect(button("Annuler").getAttribute("aria-disabled")).toBeNull();
    await click(button("Annuler"));
    expect(buttonOrNull("Désactiver et effacer")).toBeNull();
  });

  it("illisible jamais lue (genre « setup »), effacement refusé à mi-chemin (désactivée) : le refus est dit", async () => {
    engine.unreadable = 1;
    await start(ENABLED);
    expect(says("Les données de la Synthèse sont illisibles.")).toBe(true);
    expect(store.getState().digestSetup?.kind).toBe("setup");
    await click(button("Désactiver et effacer…"));
    await click(button("Désactiver et effacer"));
    expect(engine.disables).toHaveLength(1);
    await act(async () => {
      engine.events?.digest(OFFERED);
      engine.disables[0].reject(new Error("écriture\u00a0: base verrouillée."));
    });
    await flush();
    const st = store.getState();
    const out = {
      kind: st.digestSetup?.kind,
      step: st.digestSetup?.draft.step,
      error: st.digestSetup?.error,
      toast: st.toast,
      unreadable: st.digestUnreadable,
      wizardShown: says("Activer la Synthèse, étape"),
      inWindow: says("base verrouillée"),
    };
    expect(out.inWindow || (st.toast ?? "").includes("base verrouillée")).toBe(true);
  });

  it("illisible jamais lue, effacement refusé SANS rien effacer : le refus est dit dans la vue illisible (témoin)", async () => {
    engine.unreadable = 1;
    await start(ENABLED);
    await click(button("Désactiver et effacer…"));
    await click(button("Désactiver et effacer"));
    await act(async () => engine.disables[0].reject(new Error("écriture\u00a0: base verrouillée.")));
    await flush();
    expect(says("base verrouillée")).toBe(true);
  });

  it("illisible lue activée (genre « settings »), effacement refusé à mi-chemin : rebâtie en assistant, refus dit (témoin)", async () => {
    await start(ENABLED);
    await act(async () => store.setState({ digestUnreadable: "synthèses rangées illisibles." }));
    expect(says("Les données de la Synthèse sont illisibles.")).toBe(true);
    expect(store.getState().digestSetup?.kind).toBe("settings");
    await click(button("Désactiver et effacer…"));
    await click(button("Désactiver et effacer"));
    await act(async () => {
      engine.events?.digest(OFFERED);
      engine.disables[0].reject(new Error("écriture\u00a0: base verrouillée."));
    });
    await flush();
    const st = store.getState();
    expect(st.toast ?? "").toMatch(/base verrouillée/);
  });

  it("illisible rouverte pendant l'effacement (genre « setup »), refus à mi-chemin : le refus est dit (témoin, non live)", async () => {
    engine.unreadable = 1;
    await start(ENABLED);
    await click(button("Désactiver et effacer…"));
    await click(button("Désactiver et effacer"));
    await act(async () => store.closeModal());
    await act(async () => store.openDigestSetup());
    await act(async () => {
      engine.events?.digest(OFFERED);
      engine.disables[0].reject(new Error("écriture\u00a0: base verrouillée."));
    });
    await flush();
    const st = store.getState();
    expect(st.toast ?? "").toMatch(/base verrouillée/);
  });

  it("illisible jamais lue, effacement refusé à mi-chemin : à la dernière étape, l'assistant ne dit pas « refusé d'activer » pour un effacement", async () => {
    engine.unreadable = 1;
    await start(ENABLED);
    await click(button("Désactiver et effacer…"));
    await click(button("Désactiver et effacer"));
    await act(async () => {
      engine.events?.digest(OFFERED);
      engine.disables[0].reject(new Error("écriture\u00a0: base verrouillée."));
    });
    await flush();
    await goTo(5);
    const out = { activationRefusal: says("Le moteur a refusé d’activer la Synthèse"), text: says("base verrouillée"), toast: store.getState().toast };
    expect(out.activationRefusal).toBe(false);
  });

  it("réglages, « Enregistrer » parti de cette fenêtre, puis « Désactiver et effacer… » : la question dit que l'enregistrement attend, et « Annuler » renonce", async () => {
    await start(ENABLED);
    await act(async () => store.editDigestDraft({ model: "modele-1" }));
    await click(button("Enregistrer"));
    expect(store.getState().digestSetup?.saving).toBe(true);
    await click(button("Désactiver et effacer…"));
    expect(button("Annuler").getAttribute("aria-disabled")).toBeNull();
    expect(button("Désactiver et effacer").getAttribute("aria-busy")).toBe("true");
    const note = button("Désactiver et effacer").getAttribute("aria-describedby");
    expect(note && document.getElementById(note)?.textContent).toMatch(/Enregistrer\u00a0» attend la réponse du moteur/);
    await click(button("Annuler"));
    expect(buttonOrNull("Désactiver et effacer")).toBeNull();
  });

  it("réglages, « Enregistrer » parti de cette fenêtre, effacement confirmé : rien ne part, et la question le dit", async () => {
    await start(ENABLED);
    await act(async () => store.editDigestDraft({ model: "modele-1" }));
    await click(button("Enregistrer"));
    await click(button("Désactiver et effacer…"));
    await click(button("Désactiver et effacer"));
    expect(engine.disables).toHaveLength(0);
    expect(says("Enregistrer\u00a0» attend la réponse du moteur")).toBe(true);
    await act(async () => engine.configures[0].resolve({ ...ENABLED, config: { ...CONFIG, service: { ...CONFIG.service, model: "modele-1" } } }));
    await flush();
    expect(engine.disables).toHaveLength(0);
  });

  it("l'assistant rouvert pendant « Activer », dernière étape : l'attente est dite et reliée à « Activer » ; à une étape antérieure, rien", async () => {
    await startWizard();
    await act(async () => store.editDigestDraft({ baseUrl: URL_A, model: "modele", step: 5 }));
    await click(button("Activer"));
    expect(says("attend la réponse du moteur")).toBe(false);
    await escape();
    await act(async () => store.openDigestSetup());
    const ids = (button("Activer").getAttribute("aria-describedby") ?? "").split(" ").filter(Boolean);
    const linked = ids.some((id) => document.getElementById(id)?.textContent?.includes("attend la réponse du moteur"));
    const dangling = ids.filter((id) => !document.getElementById(id));
    const out = { said: says("attend la réponse du moteur"), ids, linked, dangling };
    await goTo(4);
    const earlier = { said: says("attend la réponse du moteur") };
    await goTo(5);
    // Entrée sur « Activer » : un clic, avalé ; l'attente reste dite.
    await act(async () => button("Activer").dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })));
    await click(button("Activer"));
    const sentCount = engine.configures.length;
    await act(async () => engine.configures[0].resolve({ ...ENABLED, config: { ...CONFIG, service: { ...CONFIG.service, model: "modele" } } }));
    await flush();
    const after = { said: says("attend la réponse du moteur"), kind: store.getState().digestSetup?.kind, modal: store.getState().modal };
    expect(out.said).toBe(true);
    expect(linked).toBe(true);
    expect(dangling).toEqual([]);
    expect(earlier.said).toBe(false);
    expect(sentCount).toBe(1);
    expect(after.said).toBe(false);
  });

  it("illisible, rouverte pendant l'effacement : la question rouverte dit l'attente, reliée à la confirmation, et « Annuler » renonce", async () => {
    engine.unreadable = 1;
    await start(ENABLED);
    await click(button("Désactiver et effacer…"));
    await click(button("Désactiver et effacer"));
    await act(async () => store.closeModal());
    await act(async () => store.openDigestSetup());
    await click(button("Désactiver et effacer…"));
    const q = button("Désactiver et effacer").getAttribute("aria-describedby");
    const out = {
      said: says("attend la réponse du moteur"),
      linked: !!q && !!document.getElementById(q)?.textContent?.includes("attend la réponse du moteur"),
      cancelDisabled: button("Annuler").getAttribute("aria-disabled"),
    };
    await click(button("Annuler"));
    const cancelled = buttonOrNull("Désactiver et effacer") === null;
    expect(out.said).toBe(true);
    expect(out.linked).toBe(true);
    expect(cancelled).toBe(true);
  });

  it("l'effacement parti de cette fenêtre (illisible) : « Annuler » reste sans effet, et rien ne dit une autre ouverture", async () => {
    engine.unreadable = 1;
    await start(ENABLED);
    await click(button("Désactiver et effacer…"));
    await click(button("Désactiver et effacer"));
    const out = { said: says("attend la réponse du moteur"), cancelDisabled: button("Annuler").getAttribute("aria-disabled") };
    await click(button("Annuler"));
    const kept = buttonOrNull("Désactiver et effacer") !== null;
    expect(out.said).toBe(false);
    expect(kept).toBe(true);
  });

  it("réglages rouverts pendant « Enregistrer », la question ouverte ; refusé (non rebâtie) : la note part, la confirmation devient active et part", async () => {
    await start(ENABLED);
    await act(async () => store.editDigestDraft({ model: "modele-1" }));
    await click(button("Enregistrer"));
    await escape();
    await act(async () => store.openDigestSetup());
    await click(button("Désactiver et effacer…"));
    expect(button("Désactiver et effacer").getAttribute("aria-describedby")).not.toBeNull();
    await act(async () => engine.configures[0].reject(new Error("le service a refusé.")));
    await flush();
    const out = {
      said: says("attend la réponse du moteur"),
      described: button("Désactiver et effacer").getAttribute("aria-describedby"),
      busy: button("Désactiver et effacer").getAttribute("aria-busy"),
      toast: store.getState().toast,
    };
    await click(button("Désactiver et effacer"));
    expect(out.said).toBe(false);
    expect(out.described).toBeNull();
    expect(out.busy).toBeNull();
    expect(engine.disables).toHaveLength(1);
  });

  // ------------------------------------------- un refus se lit où l'agent est ; la fenêtre suit ce qui est relu

  it("« Activer » en vol, « Précédent », puis refus : il se lit à cette étape, reste en tournant les pages, et part avec la saisie suivante", async () => {
    await startWizard();
    await act(async () => store.editDigestDraft({ baseUrl: URL_A, model: "modele", step: 5 }));
    await click(button("Activer"));
    await click(button("Précédent"));
    await act(async () => engine.configures[0].reject(new Error("le service a refusé.")));
    await flush();
    expect(says("étape 5 sur 6")).toBe(true);
    expect(says("le service a refusé.")).toBe(true);
    await click(button("Suivant"));
    expect(says("étape 6 sur 6")).toBe(true);
    expect(says("le service a refusé.")).toBe(true);
    await goTo(1);
    await type(field("Adresse du service"), URL_B);
    expect(says("le service a refusé.")).toBe(false);
  });

  for (const [how, read] of [
    ["au « prêt » suivant", () => engine.events?.session(READY)],
    ["par l'événement du moteur", () => engine.events?.digest(ENABLED)],
  ] as const) {
    it(`illisible au lancement, relue activée ${how}, fenêtre ouverte : les réglages rangés, pas l'assistant`, async () => {
      engine.unreadable = 1;
      await start(ENABLED);
      expect(says("Le moteur ne peut pas lire la Synthèse")).toBe(true);
      await act(async () => read());
      await flush();
      expect(store.getState().digest.enabled).toBe(true);
      expect(says("Activer la Synthèse, étape")).toBe(false);
      expect(says("Le service, les canaux lus, la consigne et le rythme.")).toBe(true);
      expect(store.getState().digestSetup?.draft.brief).toBe(CONFIG.brief);
      expect(store.getState().toast).toBeNull();
    });
  }

  it("illisible, effacement refusé, puis relue désactivée : l'assistant ne montre pas ce refus comme celui d'une activation", async () => {
    engine.unreadable = 1;
    await start(OFFERED);
    await click(button("Désactiver et effacer…"));
    await click(button("Désactiver et effacer"));
    await act(async () => engine.disables[0].reject(new Error("écriture\u00a0: base verrouillée.")));
    expect(says("base verrouillée")).toBe(true);
    await act(async () => engine.events?.digest(OFFERED));
    expect(says("étape 1 sur 6")).toBe(true);
    expect(says("base verrouillée")).toBe(false);
  });

  for (const when of ["avant", "depuis"]) {
    it(`réglages changés ${when} le clic d'effacement, Échap, refus sans rien effacer : le refus, puis ce qui s'est perdu`, async () => {
      await start(ENABLED);
      if (when === "avant") await act(async () => store.editDigestDraft({ model: "modele-1" }));
      await click(button("Désactiver et effacer…"));
      await click(button("Désactiver et effacer"));
      if (when === "depuis") await act(async () => store.editDigestDraft({ model: "modele-2" }));
      await escapeOnFocus();
      expect(store.getState().modal).toBeNull();
      expect(store.getState().toast).toBeNull();
      await act(async () => engine.disables[0].reject(new Error("écriture\u00a0: base verrouillée.")));
      expect(store.getState().toast).toMatch(/désactivation a échoué.*base verrouillée.*vos changements n’ont pas été enregistrés/);
    });
  }

  it("réglages changés, Échap pendant l'effacement, refus à mi-chemin (désactivée) : le refus seul, les réglages sont effacés", async () => {
    await start(ENABLED);
    await act(async () => store.editDigestDraft({ model: "modele-1" }));
    await click(button("Désactiver et effacer…"));
    await click(button("Désactiver et effacer"));
    await escapeOnFocus();
    await act(async () => engine.events?.digest(OFFERED));
    await act(async () => engine.disables[0].reject(new Error("écriture\u00a0: base verrouillée.")));
    expect(store.getState().toast).toMatch(/désactivation a échoué.*base verrouillée/);
    expect(store.getState().toast).not.toMatch(/vos changements/);
  });

  it("« Activer » accepté, l'assistant resté ouvert sur une saisie faite depuis : un état reçu du moteur ne l'emporte pas", async () => {
    await startWizard();
    await act(async () => store.editDigestDraft({ baseUrl: URL_A, model: "modele", step: 5 }));
    await click(button("Activer"));
    await act(async () => store.editDigestDraft({ model: "modele-2" }));
    const [config] = engine.configures[0].args as [DigestConfig];
    await act(async () => engine.configures[0].resolve({ ...ENABLED, config }));
    await flush();
    expect(store.getState().digest.enabled).toBe(true);
    expect(store.getState().digestSetup).toMatchObject({ kind: "setup", saving: false });
    await act(async () => engine.events?.digest({ ...ENABLED, config }));
    expect(store.getState().digestSetup).toMatchObject({ kind: "setup", draft: { model: "modele-2" } });
  });

  it("une perte déjà dite avec un « Enregistrer » refusé n'est pas redite avec l'effacement refusé qui suit, parti de la vue illisible", async () => {
    await start(ENABLED);
    await act(async () => store.editDigestDraft({ model: "modele-1" }));
    await click(button("Enregistrer"));
    await act(async () => store.editDigestDraft({ model: "modele-2" }));
    await escapeOnFocus();
    await act(async () => engine.configures[0].reject(new Error("le service a refusé.")));
    expect(store.getState().toast).toMatch(/réglages non enregistrés.*depuis le clic n’a pas été pris en compte/);
    await act(async () => store.setState({ digestUnreadable: "synthèses rangées illisibles." }));
    await act(async () => store.openDigestSetup());
    await click(button("Désactiver et effacer…"));
    await click(button("Désactiver et effacer"));
    await act(async () => store.closeModal());
    await act(async () => engine.disables[0].reject(new Error("écriture\u00a0: base verrouillée.")));
    expect(store.getState().toast).toMatch(/désactivation a échoué.*base verrouillée/);
    expect(store.getState().toast).not.toMatch(/depuis le clic/);
  });

  it("réglages changés, la question d'effacer ouverte, « Fermer » : la question de fermeture la remplace, et Échap reste", async () => {
    await start(ENABLED);
    await act(async () => store.editDigestDraft({ model: "modele-1" }));
    await click(button("Désactiver et effacer…"));
    const cross = document.querySelector<HTMLElement>('button[aria-label="Fermer"]');
    if (!cross) throw new Error("pas de croix");
    await click(cross);
    expect(buttonOrNull("Fermer sans enregistrer")).not.toBeNull();
    expect(buttonOrNull("Désactiver et effacer")).toBeNull();
    expect(document.activeElement).toBe(button("Continuer la saisie"));
    await escapeOnFocus();
    expect(store.getState().modal).toBe("digest");
    expect(buttonOrNull("Fermer sans enregistrer")).toBeNull();
    expect(buttonOrNull("Désactiver et effacer")).toBeNull();
  });

  // ------------------------------------------- illisible fenêtre ouverte, puis relue : rien ne se perd sans être dit

  /** La relecture du « prêt » suivant échoue, puis celle d'après aboutit. */
  const unreadableNow = async () => {
    engine.unreadable = 1;
    await act(async () => engine.events?.session(READY));
    await flush();
    expect(says("Le moteur ne peut pas lire la Synthèse")).toBe(true);
  };
  const readAgain = async () => {
    await act(async () => engine.events?.session(READY));
    await flush();
    expect(store.getState().digestUnreadable).toBeNull();
  };
  /** « Activer » parti, puis une saisie : ce qui est parti au clic. */
  const activateThenEdit = async () => {
    await startWizard();
    await act(async () => store.editDigestDraft({ baseUrl: URL_A, model: "modele", step: 5 }));
    await click(button("Activer"));
    await act(async () => store.editDigestDraft({ model: "modele-2" }));
    return (engine.configures[0].args as [DigestConfig])[0];
  };

  it("« Activer » accepté, l'assistant resté ouvert sur une saisie, illisible puis relue : la saisie reste", async () => {
    const config = await activateThenEdit();
    await act(async () => engine.configures[0].resolve({ ...ENABLED, config }));
    await flush();
    engine.initial = { ...ENABLED, config };
    await unreadableNow();
    await readAgain();
    expect(store.getState().digestSetup).toMatchObject({ kind: "setup", draft: { model: "modele-2" } });
  });

  it("l'assistant, un canal coché dont la règle d'accès n'est pas encore connue à la relecture : il reste coché", async () => {
    await startWizard();
    await act(async () => store.editDigestDraft({ rooms: ["!a:exemple.org", "!b:exemple.org"] }));
    await unreadableNow();
    engine.initial = {
      ...OFFERED,
      joinedRooms: JOINED.map((room) => (room.roomId === "!b:exemple.org" ? { ...room, exclusion: "unknownRule" as const } : room)),
    };
    await readAgain();
    expect(store.getState().digestSetup?.draft.rooms).toEqual(["!a:exemple.org", "!b:exemple.org"]);
  });

  it("l'assistant rouvert pendant « Activer », une saisie depuis, illisible puis relue désactivée : la saisie est à l'écran, rien n'est dit perdu", async () => {
    await startWizard();
    await act(async () => store.editDigestDraft({ baseUrl: URL_A, model: "modele", step: 5 }));
    await click(button("Activer"));
    await act(async () => store.closeModal());
    await act(async () => store.openDigestSetup());
    await act(async () => store.editDigestDraft({ model: "modele-2" }));
    await unreadableNow();
    await act(async () => store.setState({ toast: null }));
    await readAgain();
    expect(store.getState().digestSetup?.draft.model).toBe("modele-2");
    expect(store.getState().toast).toBeNull();
  });

  it("« Activer » refusé pendant que la Synthèse est illisible, puis relue désactivée : le refus se lit encore dans l'assistant", async () => {
    await startWizard();
    await act(async () => store.editDigestDraft({ baseUrl: URL_A, model: "modele", step: 5 }));
    await click(button("Activer"));
    await unreadableNow();
    await act(async () => engine.configures[0].reject(new Error("le service a refusé.")));
    await act(async () => engine.events?.digest(OFFERED));
    await flush();
    expect(says("Le moteur a refusé d’activer la Synthèse\u00a0: le service a refusé.")).toBe(true);
  });

  it("l'assistant déjà rempli, illisible puis relue désactivée : les réponses et l'étape restent", async () => {
    await startWizard();
    await act(async () => store.editDigestDraft({ baseUrl: URL_A, model: "modele", step: 3 }));
    await unreadableNow();
    await readAgain();
    expect(store.getState().digestSetup?.draft).toMatchObject({ baseUrl: URL_A, model: "modele", step: 3, consent: true });
  });

  it("les réglages changés, illisible puis relue : la saisie reste à l'écran", async () => {
    await start(ENABLED);
    await act(async () => store.editDigestDraft({ model: "modele-1" }));
    await unreadableNow();
    await readAgain();
    expect(store.getState().digestSetup).toMatchObject({ kind: "settings", draft: { model: "modele-1" } });
  });

  it("l'effacement parti, illisible, « Réessayer », refus : la perte dite est celle d'une fenêtre remise à jour", async () => {
    await start(ENABLED);
    await act(async () => store.editDigestDraft({ model: "modele-1" }));
    await click(button("Désactiver et effacer…"));
    await click(button("Désactiver et effacer"));
    await unreadableNow();
    await click(button("Réessayer"));
    await flush();
    await act(async () => engine.disables[0].reject(new Error("écriture\u00a0: base verrouillée.")));
    expect(store.getState().toast).toMatch(/désactivation a échoué.*remise à jour/);
  });

  // ------------------------------------------- un avis dit ce qui est encore vrai ; le focus revient à son bouton

  it("réglages à l'écran, effacement refusé : le refus s'y lit, et part avec la saisie ou la demande suivante ; celui d'« Enregistrer » aussi", async () => {
    const refuseErase = async () => {
      const at = engine.disables.length;
      await click(button("Désactiver et effacer…"));
      await click(button("Désactiver et effacer"));
      await act(async () => engine.disables[at].reject(new Error("écriture\u00a0: base verrouillée.")));
      expect(says("Le moteur a refusé\u00a0: écriture\u00a0: base verrouillée.")).toBe(true);
      await click(button("Annuler"));
    };
    await start(ENABLED);
    await refuseErase();
    await act(async () => store.editDigestDraft({ model: "modele-1" }));
    expect(says("base verrouillée")).toBe(false);
    await refuseErase();
    await click(button("Enregistrer"));
    expect(says("base verrouillée")).toBe(false);
    await act(async () => engine.configures[0].reject(new Error("le service a refusé.")));
    expect(says("Le moteur a refusé\u00a0: le service a refusé.")).toBe(true);
    await click(button("Désactiver et effacer…"));
    await click(button("Désactiver et effacer"));
    expect(says("le service a refusé.")).toBe(false);
  });

  it("l'avis « ce que vous avez changé depuis ne l'est pas » reste en changeant d'étape", async () => {
    const config = await activateThenEdit();
    await act(async () => engine.configures[0].resolve({ ...ENABLED, config }));
    await flush();
    await click(button("Précédent"));
    expect(says("Ce que vous avez changé depuis ne l’est pas")).toBe(true);
  });

  for (const where of ["l'assistant", "les réglages"]) {
    it(`l'avis « la fenêtre de confirmation ne s'est pas ouverte » part une fois la fenêtre rouverte, dans ${where}`, async () => {
      const wizard = where === "l'assistant";
      if (wizard) await activateThenEdit();
      else {
        await start(ENABLED);
        await act(async () => store.editDigestDraft({ baseUrl: URL_B }));
        await click(button("Enregistrer"));
      }
      const [config] = engine.configures[0].args as [DigestConfig];
      const wait: DigestState = { ...ENABLED, hasKey: false, pendingAddress: config.service.baseUrl, config };
      await act(async () => engine.events?.digest(wait));
      await act(async () => engine.configures[0].reject(new Error("la fenêtre n'a pas pu être créée.")));
      await flush();
      expect(says("la fenêtre de confirmation ne s’est pas ouverte")).toBe(true);
      if (wizard) await goTo(1);
      await click(button("Rouvrir la fenêtre de confirmation"));
      await act(async () => engine.requests[0].resolve(wait));
      await flush();
      expect(says("la fenêtre de confirmation ne s’est pas ouverte")).toBe(false);
      expect(says("Ce que vous avez changé depuis ne l’est pas")).toBe(wizard);
    });
  }

  it("la question d'effacer, un raccourci global, puis « Continuer la saisie » : le focus revient à « Désactiver et effacer… »", async () => {
    await start(ENABLED);
    await act(async () => store.editDigestDraft({ model: "modele-1" }));
    button("Désactiver et effacer…").focus();
    await click(button("Désactiver et effacer…"));
    await act(async () => void store.digestAsksBeforeLeaving());
    await click(button("Continuer la saisie"));
    await flush();
    expect(document.activeElement).toBe(button("Désactiver et effacer…"));
  });

  // ------------------------------------------- Échap dans la vue illisible et sur la consigne ; un compte quitté

  it("vue illisible, l'effacement parti : Échap traverse la question, et ferme la fenêtre comme dans l'app", async () => {
    engine.unreadable = 1;
    await start(ENABLED);
    await click(button("Désactiver et effacer…"));
    await click(button("Désactiver et effacer"));
    let reached = 0;
    const app = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || e.defaultPrevented) return;
      reached++;
      store.closeModal();
    };
    window.addEventListener("keydown", app);
    try {
      await escapeOnFocus();
    } finally {
      window.removeEventListener("keydown", app);
    }
    expect(reached).toBe(1);
    expect(store.getState().modal).toBeNull();
    await act(async () => engine.disables[0].reject(new Error("écriture\u00a0: base verrouillée.")));
    expect(store.getState().toast).toMatch(/désactivation a échoué.*base verrouillée/);
  });

  it("vue illisible, « Enregistrer » en vol, la question ouverte : Échap y renonce, et rend le focus à son bouton", async () => {
    await start(ENABLED);
    await act(async () => store.editDigestDraft({ model: "modele-1" }));
    await click(button("Enregistrer"));
    engine.unreadable = 1;
    await act(async () => engine.events?.session(READY));
    await flush();
    expect(says("Les données de la Synthèse sont illisibles.")).toBe(true);
    button("Désactiver et effacer…").focus();
    await click(button("Désactiver et effacer…"));
    await escapeOnFocus();
    expect(buttonOrNull("Désactiver et effacer")).toBeNull();
    expect(store.getState().modal).toBe("digest");
    expect(document.activeElement).toBe(button("Désactiver et effacer…"));
  });

  it("l'assistant, « Reconstruire depuis mes réponses » demandé : Échap garde la consigne et la fenêtre", async () => {
    await startWizard();
    await act(async () => store.editDigestDraft({ brief: "à la main", briefEdited: true, step: 4 }));
    await click(button("Reconstruire depuis mes réponses"));
    expect(buttonOrNull("Garder la mienne")).not.toBeNull();
    await escapeOnFocus();
    expect(buttonOrNull("Garder la mienne")).toBeNull();
    expect(store.getState().modal).toBe("digest");
    expect(store.getState().digestSetup?.draft.brief).toBe("à la main");
  });

  it("l'effacement d'un compte quitté répond pendant celui du suivant : « Annuler » reste sans effet, et rien ne dit qu'un « Enregistrer » attend", async () => {
    await start(ENABLED);
    await click(button("Désactiver et effacer…"));
    await click(button("Désactiver et effacer"));
    await act(async () => store.enterDemo());
    await act(async () => store.openDigestSetup());
    await click(button("Désactiver et effacer…"));
    await click(button("Désactiver et effacer"));
    expect(engine.disables).toHaveLength(2);
    await act(async () => engine.disables[0].reject(new Error("tardif.")));
    await flush();
    expect(button("Annuler").getAttribute("aria-disabled")).toBe("true");
    expect(says("attend la réponse du moteur")).toBe(false);
  });
});

describe("le moteur de synthèse (iterion) se télécharge seul, l'accord donné (#1023)", () => {
  beforeEach(() => {
    (globalThis as unknown as { IS_REACT_ACT_ENVIRONMENT: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
    engine.installs.length = 0;
    engine.unreadable = 0;
  });

  afterEach(async () => {
    await act(async () => root.unmount());
    host.remove();
    await act(async () => engine.events?.session({ kind: "loggedOut", error: null }));
  });

  /** La case de l'étape 1, par le début de son libellé. */
  const consentBox = (): HTMLInputElement => {
    const label = [...document.querySelectorAll("label")].find((l) => l.textContent?.startsWith("J’ai compris"));
    const input = label?.querySelector("input");
    if (!(input instanceof HTMLInputElement)) throw new Error("pas de case « J’ai compris… »");
    return input;
  };
  /** La ligne d'état du moteur de synthèse, qui reçoit le focus de ce qui disparaît. */
  const engineStatus = () =>
    [...document.querySelectorAll("p")].find((p) => /moteur de synthèse \(iterion\)/.test(p.textContent ?? "") && p.getAttribute("tabindex") === "-1") ?? null;
  const fail = async (i: number) => {
    await act(async () => engine.installs[i].reject("le téléchargement a été interrompu."));
    await flush();
  };

  it("le téléchargement échoue pendant une autre étape : un message le dit, avec où réessayer ; à l'étape du service, son alerte seule", async () => {
    await start(OFFERED, ABSENT);
    await click(consentBox());
    await click(button("Suivant"));
    await flush();
    expect(engine.installs).toHaveLength(1);
    await act(async () => store.editDigestDraft({ baseUrl: "https://modeles.exemple.fr/v1", model: "m", step: 3 }));
    await flush();
    await fail(0);
    expect(store.getState().toast).toBe(
      "Synthèse\u00a0: le téléchargement du moteur de synthèse (iterion) a échoué, «\u00a0Réessayer\u00a0» est à l’étape «\u00a0Le service\u00a0» (le téléchargement a été interrompu.)",
    );
    // À l'étape du service, le bloc du moteur le dit lui-même (role="alert") : pas de second message.
    await act(async () => store.setState({ toast: null }));
    await goTo(1);
    await click(button("Réessayer"));
    await fail(1);
    expect(store.getState().toast).toBeNull();
    expect([...document.querySelectorAll('[role="alert"]')].map((n) => n.textContent).join(" ")).toMatch(/a échoué/);
  });

  it("le téléchargement échoue fenêtre fermée : le message dit qu'il reprendra à la réouverture, et il reprend", async () => {
    await start(OFFERED, ABSENT);
    await click(consentBox());
    await click(button("Suivant"));
    await flush();
    expect(engine.installs).toHaveLength(1);
    await act(async () => store.closeModal());
    await fail(0);
    expect(store.getState().toast).toBe(
      "Synthèse\u00a0: le téléchargement du moteur de synthèse (iterion) a échoué, il reprendra à la prochaine ouverture de «\u00a0Synthèse…\u00a0» (le téléchargement a été interrompu.)",
    );
    await act(async () => store.openDigestSetup());
    await flush();
    expect(engine.installs).toHaveLength(2);
  });

  it("le téléchargement échoue l'assistant fermé, revenu à sa première étape : le message dit qu'il reprendra à l'étape du service", async () => {
    await start(OFFERED, ABSENT);
    await click(consentBox());
    await click(button("Suivant"));
    await flush();
    expect(engine.installs).toHaveLength(1);
    await goTo(0);
    await act(async () => store.closeModal());
    await fail(0);
    expect(store.getState().toast).toBe(
      "Synthèse\u00a0: le téléchargement du moteur de synthèse (iterion) a échoué, il reprendra à l’étape «\u00a0Le service\u00a0» de l’assistant (le téléchargement a été interrompu.)",
    );
    // Rouvert sur sa première étape : rien ne repart ; « Suivant » le relance.
    await act(async () => store.openDigestSetup());
    await flush();
    expect(engine.installs).toHaveLength(1);
    await click(button("Suivant"));
    await flush();
    expect(engine.installs).toHaveLength(2);
  });

  it("le téléchargement échoue après « Désactiver et effacer » : rien n'est promis à la réouverture, la reprise est à l'étape du service", async () => {
    await start(ENABLED, ABSENT);
    await flush();
    expect(engine.installs).toHaveLength(1);
    // Effacée : la Synthèse n'a plus l'accord, l'assistant rouvert repart de sa case décochée.
    await act(async () => store.setState({ digest: OFFERED, digestSetup: null, modal: null }));
    await fail(0);
    expect(store.getState().toast).toBe(
      "Synthèse\u00a0: le téléchargement du moteur de synthèse (iterion) a échoué, il reprendra à l’étape «\u00a0Le service\u00a0» de l’assistant (le téléchargement a été interrompu.)",
    );
    await act(async () => store.openDigestSetup());
    await flush();
    expect(engine.installs).toHaveLength(1);
  });

  it("rien ne part vers GitHub avant l'accord : ni la case cochée seule, ni l'étape 2 sans la case", async () => {
    await start(OFFERED, ABSENT);
    expect(store.getState().digestEngine.state).toEqual(ABSENT);
    // La case cochée, puis décochée, puis recochée, à l'étape 1 : rien.
    await click(consentBox());
    await click(consentBox());
    await click(consentBox());
    expect(consentBox().checked).toBe(true);
    await flush();
    expect(engine.installs).toHaveLength(0);
    // Un brouillon rouvert à l'étape 2 sans la case : rien non plus.
    await act(async () => store.editDigestDraft({ consent: false, step: 1 }));
    await flush();
    expect(engine.installs).toHaveLength(0);
    // L'étape 1 passée, case cochée : le téléchargement part, sans aucun clic de plus.
    await goTo(0);
    await click(consentBox());
    await click(button("Suivant"));
    await flush();
    expect(engine.installs).toHaveLength(1);
    expect(engine.installs[0].args).toEqual([]);
    expect(store.getState().digestEngine.download).toEqual({ percent: null });
    expect(buttonOrNull("Réessayer")).toBeNull();
    expect([...document.querySelectorAll("button")].some((b) => /^Télécharger/.test(b.textContent ?? ""))).toBe(false);
    expect(engineStatus()?.textContent).toBe("Téléchargement du moteur de synthèse (iterion)…");
    expect(document.querySelector('progress[aria-label="Téléchargement du moteur de synthèse (iterion)"]')).not.toBeNull();
  });

  it("un assistant rouvert, l'accord déjà dans son brouillon : le téléchargement repart seul", async () => {
    await start(OFFERED, ABSENT);
    await act(async () => store.editDigestDraft({ consent: true, step: 3 }));
    await flush();
    expect(engine.installs).toHaveLength(1);
  });

  it("jamais deux téléchargements : ni en revenant à l'étape 1, ni dans une fenêtre rouverte", async () => {
    await start(OFFERED, ABSENT);
    await click(consentBox());
    await click(button("Suivant"));
    await flush();
    expect(engine.installs).toHaveLength(1);
    await click(button("Précédent"));
    await click(button("Suivant"));
    await flush();
    await act(async () => store.closeModal());
    await act(async () => store.openDigestSetup());
    await flush();
    expect(engine.installs).toHaveLength(1);
    await act(async () => engine.installs[0].resolve(INSTALLED));
    await flush();
    expect(says("Le moteur de synthèse (iterion) est téléchargé (version 1.0.0).")).toBe(true);
    expect(engine.installs).toHaveLength(1);
  });

  it("un échec ne relance rien de lui-même : seul « Réessayer » relance", async () => {
    await start(OFFERED, ABSENT);
    await click(consentBox());
    await click(button("Suivant"));
    await flush();
    await fail(0);
    expect(says("Le téléchargement du moteur de synthèse (iterion) a échoué\u00a0: le téléchargement a été interrompu.")).toBe(true);
    expect(engine.installs).toHaveLength(1);
    // Les étapes d'avant et d'après ne relancent rien.
    await click(button("Précédent"));
    await click(button("Suivant"));
    await flush();
    expect(engine.installs).toHaveLength(1);
    const retry = button("Réessayer");
    expect(retry.getAttribute("aria-describedby")).toBeTruthy();
    expect(document.getElementById(retry.getAttribute("aria-describedby")!)?.textContent).toMatch(/a échoué/);
    await click(retry);
    await flush();
    expect(engine.installs).toHaveLength(2);
    expect(buttonOrNull("Réessayer")).toBeNull();
  });

  it("le focus : de « Réessayer » à la ligne d'état, qui le garde jusqu'à la fin ; un nouvel échec le rend à « Réessayer »", async () => {
    await start(OFFERED, ABSENT);
    await click(consentBox());
    await click(button("Suivant"));
    await flush();
    await fail(0);
    button("Réessayer").focus();
    await click(button("Réessayer"));
    await flush();
    const status = engineStatus();
    expect(status?.textContent).toBe("Téléchargement du moteur de synthèse (iterion)…");
    expect(document.activeElement).toBe(status);
    await fail(1);
    expect(document.activeElement).toBe(button("Réessayer"));
    await click(button("Réessayer"));
    await flush();
    await act(async () => engine.installs[2].resolve(INSTALLED));
    await flush();
    // Le même élément, qui dit maintenant la fin.
    expect(document.activeElement?.textContent).toBe("Le moteur de synthèse (iterion) est téléchargé (version 1.0.0).");
  });

  it("une annonce répétée laisse sa réécriture en attente : arrêtée avec l'essai, elle ne part ni dans le suivant, ni après le fichier", async () => {
    await start(OFFERED);
    const dit = "Moteur de synthèse (iterion) téléchargé.";
    await act(async () => store.setState({ spoken: null }));
    await act(async () => store.announce(dit));
    expect(store.getState().spoken).toBe(dit);
    // Répétée aussitôt : la phrase s'efface, pour être réécrite 100 ms plus tard.
    await act(async () => store.announce(dit));
    expect(store.getState().spoken).toBeNull();
    // Cette réécriture attend encore à la fin de l'essai (#1743) : les crochets de fin l'arrêtent.
    // `onTestFinished` vient après eux tous ; sans l'arrêt, elle serait partie entre-temps.
    onTestFinished(async () => {
      await new Promise((resolve) => setTimeout(resolve, 150));
      expect(store.getState().spoken).toBeNull();
    });
  });

  it("l'agent ailleurs dans la fenêtre : un échec ne lui prend pas le focus", async () => {
    await start(OFFERED, ABSENT);
    await click(consentBox());
    await click(button("Suivant"));
    await flush();
    field("Adresse du service").focus();
    await fail(0);
    expect(document.activeElement).toBe(field("Adresse du service"));
  });

  it("réglages, la Synthèse activée, son moteur à télécharger de nouveau : il part seul à l'ouverture", async () => {
    await start(ENABLED, ABSENT);
    expect(engine.installs).toHaveLength(1);
    expect(says("Téléchargement du moteur de synthèse (iterion)…")).toBe(true);
    await fail(0);
    expect(engine.installs).toHaveLength(1);
    await click(button("Réessayer"));
    await flush();
    expect(engine.installs).toHaveLength(2);
  });});
