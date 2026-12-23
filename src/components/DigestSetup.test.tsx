// @vitest-environment jsdom
// La clé du service dans la fenêtre de la Synthèse (#1023) : la fenêtre dessinée pour de vrai
// (React, jsdom), le moteur remplacé par un faux qui note chaque demande. Ce que la page envoie
// avec la clé, dans les deux ordres de saisie et pour ses six envois (« Vérifier », « Essayer »,
// « Activer » ou « Enregistrer », dans l'assistant et dans les réglages), et où la clé reste.

import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Modal } from "../lib/store";
import type { Backend, BackendEvents, DigestConfig, DigestState, Engine } from "../lib/types";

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
    models: [] as Pending<[string, string | null]>[],
    previews: [] as Pending<[DigestConfig, string | null]>[],
    configures: [] as Pending<[DigestConfig, string | null]>[],
    disables: [] as Pending<[]>[],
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
          iterionState: async () => engine.iterion,
          iterionInstall: async () => engine.iterion,
        } as Record<string, unknown>,
        { get: (target, name: string) => (name in target ? target[name] : async () => undefined) },
      ) as unknown as Backend,
  };
});

const store = await import("../lib/store");
// Comme dans l'app : la fenêtre est dessinée par `Modals`, tant que `modal === "digest"`.
const { Modals } = await import("./Dialogs");
const { NO_DIGEST } = await import("../lib/digest");
const { NO_ANSWERS } = await import("../lib/digest-brief");

const URL_A = "https://modeles.exemple.fr/v1";
const URL_B = "https://autre-service.exemple.com/v1";
const KEY_A2 = "CLE-FACTICE-A2-1023";
const KEY_B = "CLE-FACTICE-B-1023";

const CONFIG: DigestConfig = {
  service: { baseUrl: URL_A, model: "modele", effort: null },
  scope: { kind: "selected", rooms: ["!a:exemple.org"] },
  brief: "Ma consigne.",
  answers: NO_ANSWERS,
  schedule: { kind: "manual" },
  banner: false,
};
/** Activée, la clé rangée pour A. */
const ENABLED: DigestState = { ...NO_DIGEST, available: true, enabled: true, hasKey: true, config: CONFIG };
const OFFERED: DigestState = { ...NO_DIGEST, available: true };
const INSTALLED: Engine = { supported: true, version: "1.0.0", size: 96_000_000, installed: true };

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

const flush = () => act(async () => {});

function field(label: string): HTMLInputElement {
  const node = [...document.querySelectorAll("label")].find((l) => l.textContent?.trim() === label);
  if (!node) throw new Error(`pas de champ « ${label} »`);
  const input = document.getElementById(node.htmlFor);
  if (!(input instanceof HTMLInputElement)) throw new Error(`« ${label} » n'est pas un champ`);
  return input;
}

function button(name: string): HTMLButtonElement {
  const found = [...document.querySelectorAll("button")].find((b) => b.textContent?.trim() === name);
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

async function start(initial: DigestState) {
  engine.initial = initial;
  engine.iterion = INSTALLED;
  await store.enterDemo();
  host = document.createElement("div");
  document.body.append(host);
  root = createRoot(host);
  await act(async () => root.render(<DigestWindowOnly />));
  await act(async () => store.openDigestSetup());
  // Le message bref d'un essai précédent ne se lit pas dans celui-ci.
  await act(async () => store.setState({ toast: null }));
  await flush();
}

/** Les trois envois d'une fenêtre, tels que le moteur les a reçus : [adresse, clé]. */
const sent = () => ({
  models: engine.models.map((call) => call.args),
  previews: engine.previews.map((call) => [call.args[0].service.baseUrl, call.args[1]]),
  configures: engine.configures.map((call) => [call.args[0].service.baseUrl, call.args[1]]),
});
const says = (text: string) => document.body.textContent?.includes(text) ?? false;

/** L'assistant, consentement donné, à l'étape du service. */
async function startWizard() {
  await start(OFFERED);
  await act(async () => store.editDigestDraft({ consent: true, step: 1, rooms: ["!a:exemple.org"] }));
}
const goTo = (step: number) => act(async () => store.editDigestDraft({ step }));

describe("la clé du service dans la fenêtre de la Synthèse (#1023)", () => {
  beforeEach(() => {
    (globalThis as unknown as { IS_REACT_ACT_ENVIRONMENT: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
    for (const list of [engine.models, engine.previews, engine.configures, engine.disables]) list.length = 0;
    engine.unreadable = 0;
  });

  afterEach(async () => {
    await act(async () => root.unmount());
    host.remove();
    await act(async () => engine.events?.session({ kind: "loggedOut", error: null }));
  });

  // ------------------------------------------------------------------ réglages

  it("réglages, champ vide : les trois envois gardent la clé rangée (null), vers l'adresse rangée", async () => {
    await start(ENABLED);
    await click(button("Vérifier"));
    await click(button("Essayer"));
    await click(button("Enregistrer"));
    expect(sent()).toEqual({ models: [[URL_A, null]], previews: [[URL_A, null]], configures: [[URL_A, null]] });
  });

  it("réglages, l'adresse puis la clé : les trois envois portent la clé tapée pour cette adresse", async () => {
    await start(ENABLED);
    await type(field("Adresse du service"), URL_B);
    await type(field("Clé du service"), KEY_B);
    await click(button("Vérifier"));
    await click(button("Essayer"));
    await click(button("Enregistrer"));
    expect(sent()).toEqual({ models: [[URL_B, KEY_B]], previews: [[URL_B, KEY_B]], configures: [[URL_B, KEY_B]] });
  });

  it("réglages, la clé puis l'adresse : la clé tapée pour A est effacée, aucun des trois envois ne la porte à B", async () => {
    await start(ENABLED);
    await type(field("Clé du service"), KEY_A2);
    await type(field("Adresse du service"), URL_B);
    expect(field("Clé du service").value).toBe("");
    expect(field("Clé du service").required).toBe(true);
    await click(button("Vérifier"));
    expect(says("la clé du service est à saisir pour cette adresse.")).toBe(true);
    expect(button("Essayer").disabled).toBe(true);
    expect(button("Enregistrer").disabled).toBe(true);
    await click(button("Essayer"));
    await click(button("Enregistrer"));
    expect(sent()).toEqual({ models: [], previews: [], configures: [] });
  });

  it("réglages, A → B avec la clé de B, puis retour à A : la clé de B ne part pas pour A, et la clé rangée ne la remplace pas en silence", async () => {
    await start(ENABLED);
    await type(field("Adresse du service"), URL_B);
    await type(field("Clé du service"), KEY_B);
    await type(field("Adresse du service"), URL_A);
    expect(field("Clé du service").value).toBe("");
    // La fenêtre le dit à côté du champ, et exige la clé : aucun des trois envois ne part sans elle.
    expect(says("La clé que vous aviez tapée a été effacée, l’adresse ayant changé")).toBe(true);
    expect(field("Clé du service").required).toBe(true);
    expect(button("Enregistrer").disabled).toBe(true);
    expect(button("Essayer").disabled).toBe(true);
    await click(button("Vérifier"));
    await click(button("Essayer"));
    await click(button("Enregistrer"));
    expect(sent()).toEqual({ models: [], previews: [], configures: [] });
    // Retapée pour A, elle part pour A.
    await type(field("Clé du service"), KEY_A2);
    expect(says("La clé que vous aviez tapée a été effacée")).toBe(false);
    await click(button("Enregistrer"));
    expect(sent().configures).toEqual([[URL_A, KEY_A2]]);
  });

  for (const same of [`${URL_A}/`, "https://Modeles.Exemple.FR/v1", "https://modeles.exemple.fr:443/v1"]) {
    it(`réglages, une clé neuve puis l'adresse retouchée en « ${same} », la même pour le moteur : la clé neuve reste et part`, async () => {
      await start(ENABLED);
      await type(field("Clé du service"), KEY_A2);
      await type(field("Adresse du service"), same);
      expect(field("Clé du service").value).toBe(KEY_A2);
      expect(says("La clé que vous aviez tapée a été effacée")).toBe(false);
      await click(button("Enregistrer"));
      // L'adresse part comme elle est écrite : c'est le moteur qui la range.
      expect(sent().configures).toEqual([[same, KEY_A2]]);
    });
  }

  it("réglages, une clé neuve, l'adresse retouchée par une autre puis revenue : « Enregistrer » ne garde pas l'ancienne clé en silence", async () => {
    await start(ENABLED);
    await type(field("Clé du service"), KEY_A2);
    await type(field("Adresse du service"), `${URL_A}x`);
    await type(field("Adresse du service"), URL_A);
    expect(field("Clé du service").value).toBe("");
    expect(says("La clé que vous aviez tapée a été effacée, l’adresse ayant changé")).toBe(true);
    expect(button("Enregistrer").disabled).toBe(true);
    await click(button("Enregistrer"));
    await click(button("Vérifier"));
    expect(sent()).toEqual({ models: [], previews: [], configures: [] });
  });

  it("réglages, une clé tapée puis vidée à la main n'en est plus une : changer d'adresse et y revenir garde la clé rangée", async () => {
    await start(ENABLED);
    await type(field("Clé du service"), KEY_A2);
    await type(field("Clé du service"), " ");
    await type(field("Adresse du service"), URL_B);
    await type(field("Adresse du service"), URL_A);
    expect(says("La clé que vous aviez tapée a été effacée")).toBe(false);
    await click(button("Enregistrer"));
    expect(sent().configures).toEqual([[URL_A, null]]);
  });

  it("assistant, la clé effacée par un changement d'adresse reste exigée à toutes les étapes, l'adresse revenue ou non", async () => {
    await start(ENABLED);
    await act(async () => engine.events?.digest(OFFERED));
    await act(async () => store.openDigestSetup());
    await act(async () => store.editDigestDraft({ consent: true, step: 1, rooms: ["!a:exemple.org"] }));
    await type(field("Adresse du service"), URL_A);
    await type(field("Clé du service"), KEY_A2);
    await type(field("Modèle"), "modele");
    await type(field("Adresse du service"), `${URL_A}x`);
    await type(field("Adresse du service"), URL_A);
    expect(button("Suivant").disabled).toBe(true);
    expect(says("La clé que vous aviez tapée a été effacée, l’adresse ayant changé")).toBe(true);
    await goTo(5);
    expect(button("Activer").disabled).toBe(true);
    expect(says("Saisissez la clé du service, à l’étape 2.")).toBe(true);
  });

  // ------------------------------------------------------------------ la question de fermeture

  it("la question de fermeture tombée d'elle-même (clé effacée) ne revient pas quand la clé est retapée", async () => {
    await startWizard();
    await type(field("Adresse du service"), URL_A);
    await type(field("Clé du service"), KEY_A2);
    await click(button("Fermer"));
    expect(says("La clé saisie sera oubliée à la fermeture.")).toBe(true);
    // Plus rien à perdre : la question tombe, et le pied de la fenêtre revient.
    await type(field("Clé du service"), "");
    expect(says("La clé saisie sera oubliée à la fermeture.")).toBe(false);
    expect(button("Suivant").closest<HTMLElement>(".dialog-foot")?.style.display).toBe("");
    // Une clé retapée : personne n'a demandé à fermer, la question ne revient pas.
    await type(field("Clé du service"), "A");
    expect(says("La clé saisie sera oubliée à la fermeture.")).toBe(false);
    expect(field("Clé du service").value).toBe("A");
  });

  it("après « Activer », l'assistant resté ouvert sur une saisie faite pendant l'attente : fermer dit ce qui sera perdu, sans promettre de le garder", async () => {
    await startWizard();
    await type(field("Adresse du service"), URL_A);
    await type(field("Clé du service"), KEY_A2);
    await type(field("Modèle"), "modele");
    await goTo(5);
    await click(button("Activer"));
    await act(async () => store.editDigestDraft({ schedule: { kind: "every", hours: 2 } }));
    await act(async () =>
      engine.configures[0].resolve({ ...ENABLED, config: { ...CONFIG, service: { ...CONFIG.service }, schedule: { kind: "manual" } } }),
    );
    expect(says("Les réglages ont été enregistrés tels qu’ils étaient au clic.")).toBe(true);
    await click(button("Fermer"));
    expect(says("Vos changements ne sont pas enregistrés")).toBe(true);
    expect(says("Vos autres réponses sont gardées")).toBe(false);
  });

  it("l'assistant resté ouvert après « Activer », la clé désormais rangée : une clé retapée puis effacée par un changement d'adresse reste exigée", async () => {
    await startWizard();
    await type(field("Adresse du service"), URL_A);
    await type(field("Clé du service"), KEY_A2);
    await type(field("Modèle"), "modele");
    await goTo(5);
    await click(button("Activer"));
    await act(async () => store.editDigestDraft({ schedule: { kind: "every", hours: 2 } }));
    await act(async () => engine.configures[0].resolve(ENABLED));
    // La clé du clic est rangée pour A. L'agent en tape une autre, puis retouche l'adresse et la remet.
    await goTo(1);
    await type(field("Clé du service"), KEY_B);
    await type(field("Adresse du service"), `${URL_A}x`);
    await type(field("Adresse du service"), URL_A);
    expect(field("Clé du service").value).toBe("");
    expect(button("Suivant").disabled).toBe(true);
    await goTo(5);
    expect(button("Activer").disabled).toBe(true);
    await click(button("Activer"));
    expect(sent().configures).toHaveLength(1);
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
    remind: [() => store.askReminder("r", null, message), (s) => s.remindTarget],
    "do-not-disturb": [() => store.openModal("do-not-disturb")],
    viewer: [() => store.openViewer(message), (s) => s.viewing],
  };
  const GONE = "L’assistant de la Synthèse s’est fermé\u00a0: la clé tapée n’a pas été gardée, vos autres réponses le sont.";

  /** L'assistant ouvert, une clé tapée, puis effacée par un changement d'adresse et retapée : « tapée » est vrai. */
  async function wizardWithKey() {
    await startWizard();
    await type(field("Adresse du service"), URL_B);
    await type(field("Clé du service"), KEY_B);
    await act(async () => store.setState({ toast: null }));
    expect(store.getState().digestSetup).toMatchObject({ keyTyped: true });
  }

  for (const [modal, [ask, shown]] of Object.entries(EVERY_WINDOW) as [string, (typeof EVERY_WINDOW)[keyof typeof EVERY_WINDOW]][]) {
    it(`la Synthèse ouverte, une clé tapée, « ${modal} » demandée : elle remplace la fenêtre, avec ce qu'elle montre, et c'est dit`, async () => {
      await wizardWithKey();
      await act(async () => ask());
      const state = store.getState();
      // La fenêtre demandée est là, entière ; celle de la Synthèse n'y est plus.
      expect(state.modal).toBe(modal);
      if (shown) expect(shown(state)).toBeTruthy();
      // La clé n'a été gardée nulle part, ni envoyée ; l'agent en est prévenu ; ses réponses restent.
      expect(state.toast).toBe(GONE);
      expect(state.digestSetup).toMatchObject({ keyTyped: false, keyWiped: false, draft: { baseUrl: URL_B, consent: true } });
      expect(JSON.stringify(state)).not.toContain(KEY_B);
      expect(sent()).toEqual({ models: [], previews: [], configures: [] });
      await act(async () => store.setState({ modal: null, modalRoom: null, uncleaned: null }));
    });
  }

  it("la Synthèse ouverte, une clé tapée, un canal s'ouvre : la fenêtre se ferme, et c'est dit", async () => {
    await wizardWithKey();
    // Ce que fait l'ouverture d'un canal (clic sur une notification, conversation créée) : plus de fenêtre.
    await act(async () => store.setState({ modal: null, modalRoom: null, view: "channel", channelId: "r" }));
    expect(store.getState()).toMatchObject({ modal: null, channelId: "r", toast: GONE });
    expect(store.getState().digestSetup).toMatchObject({ keyTyped: false, keyWiped: false });
    expect(sent()).toEqual({ models: [], previews: [], configures: [] });
    // Rouvert, l'assistant retrouve ce que le message promet : les réponses, sans la clé.
    await act(async () => store.openDigestSetup());
    expect(field("Adresse du service").value).toBe(URL_B);
    expect(field("Clé du service").value).toBe("");
  });

  it("« à retaper » ne survit pas à la fenêtre : remplacée puis rouverte, elle repart de zéro", async () => {
    await start(ENABLED);
    await type(field("Clé du service"), KEY_A2);
    await type(field("Adresse du service"), URL_B);
    expect(store.getState().digestSetup).toMatchObject({ keyWiped: true });
    await act(async () => store.openModal("about"));
    expect(store.getState().digestSetup).toMatchObject({ keyTyped: false, keyWiped: false });
    expect(store.getState().toast).toBe("Les réglages de la Synthèse se sont fermés\u00a0: vos changements n’ont pas été enregistrés.");
  });

  it("fermée par l'agent, question tranchée, ou sans clé tapée : aucun message", async () => {
    await wizardWithKey();
    await click(button("Fermer"));
    await click(button("Fermer"));
    expect(store.getState()).toMatchObject({ modal: null, toast: null });

    await act(async () => store.openDigestSetup());
    await act(async () => store.openModal("about"));
    expect(store.getState()).toMatchObject({ modal: "about", toast: null });
    await act(async () => store.closeModal());
  });

  it("la fenêtre démontée alors que `modal` reste « digest » (la Synthèse devenue illisible) : sa question part avec elle, un raccourci passe", async () => {
    await wizardWithKey();
    // Le moteur ne lit plus la Synthèse : l'assistant laisse la place à la fenêtre qui le dit.
    await act(async () => store.setState({ digestUnreadable: "synthèses rangées illisibles." }));
    expect(store.getState().modal).toBe("digest");
    expect(says("Le moteur ne peut pas lire la Synthèse")).toBe(true);
    let asked = true;
    await act(async () => {
      asked = store.digestAsksBeforeLeaving();
    });
    expect(asked).toBe(false);
    expect(says("La clé saisie sera oubliée à la fermeture.")).toBe(false);
    await act(async () => store.setState({ digestUnreadable: null }));
  });

  it("la fenêtre partie, sa question part avec elle : un raccourci ou le menu ouvrent ensuite leur cible", async () => {
    await wizardWithKey();
    let asked = false;
    await act(async () => {
      asked = store.digestAsksBeforeLeaving();
    });
    expect(asked).toBe(true);
    expect(says("La clé saisie sera oubliée à la fermeture.")).toBe(true);
    await act(async () => store.openModal("about"));
    expect(store.digestAsksBeforeLeaving()).toBe(false);
    await act(async () => store.closeModal());
  });

  it("réglages : la clé retapée après un essai l'efface, et efface les modèles proposés", async () => {
    await start(ENABLED);
    await click(button("Vérifier"));
    await act(async () => engine.models[0].resolve(["modele", "autre-modele"]));
    await click(button("Essayer"));
    await act(async () => engine.previews[0].resolve(null));
    expect(says("2 modèles proposés par le service.")).toBe(true);
    expect(says("Rien à signaler sur les dernières 24 heures.")).toBe(true);
    await type(field("Clé du service"), KEY_A2);
    expect(says("2 modèles proposés par le service.")).toBe(false);
    expect(says("Rien à signaler sur les dernières 24 heures.")).toBe(false);
  });

  it("réglages : une espace ajoutée au bout de l'adresse ne fait pas une autre adresse, la clé reste", async () => {
    await start(ENABLED);
    await type(field("Clé du service"), KEY_A2);
    await type(field("Adresse du service"), `${URL_A} `);
    expect(field("Clé du service").value).toBe(KEY_A2);
    await click(button("Enregistrer"));
    expect(sent().configures).toEqual([[URL_A, KEY_A2]]);
  });

  // ------------------------------------------------------------------ assistant

  it("assistant, l'adresse puis la clé : « Vérifier », « Essayer » et « Activer » portent la clé tapée pour cette adresse", async () => {
    await startWizard();
    await type(field("Adresse du service"), URL_B);
    await type(field("Clé du service"), KEY_B);
    await type(field("Modèle"), "modele");
    await click(button("Vérifier"));
    await goTo(4);
    await click(button("Essayer"));
    await goTo(5);
    await click(button("Activer"));
    expect(sent()).toEqual({ models: [[URL_B, KEY_B]], previews: [[URL_B, KEY_B]], configures: [[URL_B, KEY_B]] });
  });

  it("assistant, la clé puis l'adresse : la clé est effacée, et rien ne part sans elle, à aucune étape", async () => {
    await startWizard();
    await type(field("Adresse du service"), URL_A);
    await type(field("Clé du service"), KEY_A2);
    await type(field("Modèle"), "modele");
    await type(field("Adresse du service"), URL_B);
    expect(field("Clé du service").value).toBe("");
    expect(button("Suivant").disabled).toBe(true);
    await click(button("Vérifier"));
    await goTo(4);
    expect(button("Essayer").disabled).toBe(true);
    expect(says("Saisissez la clé du service, à l’étape 2.")).toBe(true);
    await click(button("Essayer"));
    await goTo(5);
    expect(button("Activer").disabled).toBe(true);
    await click(button("Activer"));
    expect(sent()).toEqual({ models: [], previews: [], configures: [] });
  });

  it("assistant, A → B avec la clé de B, puis retour à A : la clé de B ne part pas pour A", async () => {
    await startWizard();
    await type(field("Adresse du service"), URL_B);
    await type(field("Clé du service"), KEY_B);
    await type(field("Modèle"), "modele");
    await type(field("Adresse du service"), URL_A);
    expect(field("Clé du service").value).toBe("");
    await click(button("Vérifier"));
    await goTo(5);
    await click(button("Activer"));
    expect(sent()).toEqual({ models: [], previews: [], configures: [] });
  });

  // ------------------------------------------------------------------ où la clé reste

  it("la clé n'est que dans la propriété de son champ : ni dans son attribut, ni dans le HTML de la page", async () => {
    await startWizard();
    await type(field("Adresse du service"), URL_B);
    await type(field("Clé du service"), KEY_B);
    expect(field("Clé du service").value).toBe(KEY_B);
    expect(field("Clé du service").getAttribute("value")).toBeNull();
    expect(document.documentElement.outerHTML).not.toContain(KEY_B);
    expect(JSON.stringify(store.getState())).not.toContain(KEY_B);
    // L'étape quittée puis retrouvée, le champ reprend la clé, toujours hors du HTML.
    await goTo(2);
    await goTo(1);
    expect(field("Clé du service").value).toBe(KEY_B);
    expect(document.documentElement.outerHTML).not.toContain(KEY_B);
  });

  it("la clé ne survit pas à l'ouverture qui l'a reçue : la fenêtre rebâtie repart sans elle", async () => {
    await start(ENABLED);
    await type(field("Adresse du service"), URL_B);
    await type(field("Clé du service"), KEY_B);
    // La fenêtre est rebâtie sur place, comme après une réponse tardive du moteur : l'adresse revient à A.
    await act(async () => store.openDigestSetup());
    expect(field("Adresse du service").value).toBe(URL_A);
    expect(field("Clé du service").value).toBe("");
    await click(button("Enregistrer"));
    expect(sent().configures).toEqual([[URL_A, null]]);
  });

  it("la fenêtre rebâtie sur la même adresse repart sans la clé tapée, réglages comme assistant", async () => {
    await start(ENABLED);
    await type(field("Clé du service"), KEY_A2);
    await act(async () => store.openDigestSetup());
    expect(field("Clé du service").value).toBe("");

    await act(async () => engine.events?.digest(OFFERED));
    await act(async () => store.openDigestSetup());
    await act(async () => store.editDigestDraft({ consent: true, step: 1 }));
    await type(field("Adresse du service"), URL_B);
    await type(field("Clé du service"), KEY_B);
    await act(async () => store.openDigestSetup());
    expect(field("Adresse du service").value).toBe(URL_B);
    expect(field("Clé du service").value).toBe("");
  });

  // ------------------------------------------------ ce que la fenêtre dit perdre, elle l'a reçu

  const REBUILT = "La fenêtre de la Synthèse a été remise à jour\u00a0: ce que vous y aviez saisi depuis n’a pas été gardé.";
  const escape = () => act(async () => void document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true })));

  it("la Synthèse activée mais illisible au lancement, « Réessayer » aboutit : rien n'a été saisi, rien n'est dit perdu", async () => {
    engine.unreadable = 1;
    await start(ENABLED);
    await flush();
    expect(store.getState().digestUnreadable).not.toBeNull();
    expect(store.getState().modal).toBe("digest");
    expect(says("Le moteur ne peut pas lire la Synthèse")).toBe(true);
    await click(button("Réessayer"));
    await flush();
    await flush();
    expect(store.getState().digestUnreadable).toBeNull();
    expect(store.getState().digestSetup?.kind).toBe("settings");
    // La fenêtre illisible n'a aucun champ : rien n'a pu y être saisi.
    expect(store.getState().toast).toBeNull();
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
    // Rouverts pendant l'enregistrement : ils montrent ce qui est encore rangé. L'agent n'y tape rien.
    expect(store.getState().digestSetup?.draft.model).toBe("modele");
    await act(async () => engine.configures[0].resolve({ ...ENABLED, config: { ...CONFIG, service: { ...CONFIG.service, model: "modele-1" } } }));
    await flush();
    expect(store.getState().digestSetup?.draft.model).toBe("modele-1");
    expect(store.getState().toast).toBe("Réglages de la Synthèse enregistrés.");
  });

  it("l'assistant, « Activer » avec une adresse finie par une barre, Échap, rouvert sans rien y taper ; activée : seule l'issue est dite", async () => {
    await startWizard();
    await type(field("Adresse du service"), "https://modeles.exemple.fr/v1/");
    await type(field("Clé du service"), KEY_B);
    await act(async () => store.editDigestDraft({ model: "modele", step: 5 }));
    await flush();
    await click(button("Activer"));
    expect(engine.configures).toHaveLength(1);
    await escape();
    expect(store.getState().modal).toBeNull();
    await act(async () => store.openDigestSetup());
    await act(async () => store.setState({ toast: null }));
    const [config] = engine.configures[0].args;
    // Le moteur range l'adresse normalisée, sans la barre finale.
    await act(async () =>
      engine.configures[0].resolve({ ...ENABLED, config: { ...config, service: { ...config.service, baseUrl: URL_A } } }),
    );
    await flush();
    expect(store.getState().toast).toBe("Synthèse activée.");
  });

  it("rouvert pendant « Activer », une réponse changée et une clé tapée, remplacé par un canal : « vos autres réponses le sont », redit après l'activation, doit rester vrai", async () => {
    await startWizard();
    await type(field("Adresse du service"), URL_A);
    await type(field("Clé du service"), KEY_B);
    await act(async () => store.editDigestDraft({ model: "modele", step: 5 }));
    await flush();
    await click(button("Activer"));
    expect(engine.configures).toHaveLength(1);
    await escape();
    await act(async () => store.openDigestSetup());
    // Rouvert pendant l'attente : l'assistant, ses réponses ; l'agent en change une et retape la clé.
    expect(store.getState().digestSetup?.kind).toBe("setup");
    await act(async () => store.editDigestDraft({ answers: { ...NO_ANSWERS, role: "Juriste" }, step: 1 }));
    await type(field("Clé du service"), KEY_A2);
    // Un canal s'ouvre (clic sur une notification, conversation créée).
    await act(async () => store.setState({ modal: null, modalRoom: null, view: "channel", channelId: "r" }));
    const [sentConfig] = engine.configures[0].args;
    await act(async () => engine.configures[0].resolve({ ...ENABLED, config: sentConfig }));
    await flush();
    const said = store.getState().toast ?? "";
    await act(async () => store.openDigestSetup());
    const kept = store.getState().digestSetup?.draft.answers.role;
    // Ce que le dernier message promet doit se retrouver à la réouverture.
    // L'activation a jeté les réponses de l'assistant rouvert : le message ne promet pas de les garder.
    expect(said).toBe(
      "Synthèse activée. L’assistant de la Synthèse s’est fermé\u00a0: ce que vous avez changé depuis le clic n’a pas été pris en compte.",
    );
    expect(kept).toBe("");
  });

  it("« Enregistrer » en vol, réglages rouverts, « Désactiver et effacer » confirmé, puis fermés : rien à regretter, rien n'est dit", async () => {
    await start(ENABLED);
    await act(async () => store.editDigestDraft({ model: "modele-1" }));
    await click(button("Enregistrer"));
    await escape();
    await act(async () => store.openDigestSetup());
    await click(button("Désactiver et effacer…"));
    await click(button("Désactiver et effacer"));
    expect(engine.disables).toHaveLength(1);
    expect(store.getState().digestSetup?.saving).toBe(true);
    // Échap pendant l'effacement : la fenêtre se ferme, l'effacement est parti.
    await escape();
    expect(store.getState().modal).toBeNull();
    expect(store.getState().toast).toBeNull();
  });

  it("deux « Enregistrer » en vol (le second depuis les réglages rouverts) : chaque issue dit vrai", async () => {
    await start(ENABLED);
    await act(async () => store.editDigestDraft({ model: "modele-1" }));
    await click(button("Enregistrer"));
    await escape();
    await act(async () => store.openDigestSetup());
    await act(async () => store.editDigestDraft({ model: "modele-2" }));
    await click(button("Enregistrer"));
    expect(engine.configures).toHaveLength(2);
    const said: string[] = [];
    await act(async () => engine.configures[0].resolve({ ...ENABLED, config: { ...CONFIG, service: { ...CONFIG.service, model: "modele-1" } } }));
    await flush();
    said.push(store.getState().toast ?? "");
    await act(async () => engine.configures[1].resolve({ ...ENABLED, config: { ...CONFIG, service: { ...CONFIG.service, model: "modele-2" } } }));
    await flush();
    said.push(store.getState().toast ?? "");
    // Rien n'a été saisi depuis aucun des deux clics : aucune perte n'est vraie.
    for (const text of said) expect(text).not.toMatch(/pas été gardé|pas été pris en compte/);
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

  it("l'assistant, une réponse et une clé tapées, puis la déconnexion : aucun message ne promet les réponses gardées", async () => {
    await startWizard();
    await act(async () => store.editDigestDraft({ answers: { ...NO_ANSWERS, role: "Juriste" } }));
    await type(field("Clé du service"), KEY_B);
    await act(async () => store.setState({ toast: null }));
    await act(async () => engine.events?.session({ kind: "loggedOut", error: null }));
    await flush();
    expect(store.getState().toast ?? "").not.toMatch(/vos autres réponses le sont/);
  });

  it("rouverts pendant « Enregistrer », une clé tapée entre-temps : acceptée, la fenêtre rebâtie dit l'issue et ce qui s'y perd", async () => {
    await start(ENABLED);
    await act(async () => store.editDigestDraft({ model: "modele-1" }));
    await click(button("Enregistrer"));
    await escape();
    await act(async () => store.openDigestSetup());
    await type(field("Clé du service"), KEY_A2);
    await act(async () => engine.configures[0].resolve({ ...ENABLED, config: { ...CONFIG, service: { ...CONFIG.service, model: "modele-1" } } }));
    await flush();
    // Le même texte encore affiché (un message d'un essai précédent, réannoncé 100 ms plus tard) est vidé puis réécrit : attendre qu'il le soit.
    await vi.waitFor(() => expect(store.getState().toast).toBe(`Réglages de la Synthèse enregistrés. ${REBUILT}`));
  });
});
