// Assistant et réglages de la Synthèse (#1023) : le brouillon, les réglages qu'il donne au moteur,
// la règle de la clé, ce qui retient une étape, et les canaux regroupés comme la barre latérale.

import { describe, expect, it } from "vitest";
import { NO_DIGEST } from "./digest";
import { BRIEF_MAX, buildBrief, NO_ANSWERS } from "./digest-brief";
import {
  briefBlocker,
  channelGroups,
  chars,
  checkedModels,
  downloadPercent,
  draftChanged,
  draftConfig,
  draftFromConfig,
  joinedRooms,
  keyBlocker,
  keyRequired,
  keyToSend,
  megabytes,
  newDraft,
  NO_ENGINE,
  scheduleBlocker,
  serviceBlocker,
  SETUP_STEPS,
  stepBlocker,
  trialInputs,
  type DigestDraft,
  type DigestEngine,
} from "./digest-setup";
import type { Channel, ChannelKind, DigestConfig, DigestState, Team } from "./types";

const channel = (id: string, kind: ChannelKind, over: Partial<Channel> = {}): Channel =>
  ({ id, name: id, kind, teamIds: [], invited: false, ...over }) as Channel;
const team = (id: string, name: string): Team => ({ id, name, avatar: null, memberCount: 3, canAddChannels: false });

const CONFIG: DigestConfig = {
  service: { baseUrl: "https://modeles.exemple.fr/v1", model: "modele", effort: "high" },
  scope: { kind: "selected", rooms: ["a", "b"] },
  brief: "Ma consigne.",
  answers: { ...NO_ANSWERS, role: "Juriste" },
  schedule: { kind: "every", hours: 2 },
  banner: true,
};
const enabled = (over: Partial<DigestState> = {}): DigestState => ({
  ...NO_DIGEST,
  available: true,
  enabled: true,
  hasKey: true,
  config: CONFIG,
  ...over,
});
const ready: DigestEngine = { ...NO_ENGINE, state: { supported: true, version: "1.0.0", size: 96_000_000, installed: true } };
const draft = (over: Partial<DigestDraft> = {}): DigestDraft => ({
  ...newDraft([channel("a", "team")]),
  consent: true,
  baseUrl: "https://modeles.exemple.fr",
  model: "modele",
  ...over,
});

describe("brouillon de la Synthèse (#1023)", () => {
  it("un assistant neuf pré-coche les canaux d'équipe et les forums, rien d'autre", () => {
    const fresh = newDraft([
      channel("equipe", "team"),
      channel("forum", "forum"),
      channel("prive", "invite"),
      channel("direct", "dm"),
      channel("groupe", "group"),
      channel("invitation", "team", { invited: true }),
    ]);
    expect(fresh.rooms).toEqual(["equipe", "forum"]);
    expect(fresh).toMatchObject({ step: 0, consent: false, scope: "selected", includeDirect: false, schedule: { kind: "manual" } });
    expect(fresh.brief).toBe(buildBrief(NO_ANSWERS));
  });

  it("le brouillon des réglages reprend ce que le moteur garde", () => {
    expect(draftFromConfig(CONFIG)).toMatchObject({
      baseUrl: "https://modeles.exemple.fr/v1",
      model: "modele",
      scope: "selected",
      rooms: ["a", "b"],
      brief: "Ma consigne.",
      briefEdited: true,
      schedule: { kind: "every", hours: 2 },
    });
    const all = draftFromConfig({ ...CONFIG, scope: { kind: "all", includeDirect: true } });
    expect(all).toMatchObject({ scope: "all", includeDirect: true, rooms: [] });
  });

  it("les réglages confiés au moteur : adresse et modèle sans espaces autour, jamais de bannière, l'effort rangé gardé", () => {
    const config = draftConfig({ ...draftFromConfig(CONFIG), baseUrl: "  https://autre.exemple.fr ", model: " m2 " }, "high");
    expect(config.service).toEqual({ baseUrl: "https://autre.exemple.fr", model: "m2", effort: "high" });
    expect(config.banner).toBe(false);
    expect(config.scope).toEqual({ kind: "selected", rooms: ["a", "b"] });
    expect(config.answers).toEqual(CONFIG.answers);
    expect(draftConfig(draft({ scope: "all", includeDirect: true, rooms: ["a"] }), null).scope).toEqual({ kind: "all", includeDirect: true });
  });

  it("la clé est exigée sans clé rangée, et dès que l'adresse change, même d'un chemin", () => {
    expect(keyRequired(enabled(), "https://modeles.exemple.fr/v1")).toBe(false);
    expect(keyRequired(enabled(), " https://modeles.exemple.fr/v1 ")).toBe(false);
    expect(keyRequired(enabled(), "https://modeles.exemple.fr/v2")).toBe(true);
    expect(keyRequired(enabled(), "https://modeles.exemple.fr/V1")).toBe(true);
    expect(keyRequired(enabled(), "https://modeles.exemple.fr/v1/x")).toBe(true);
    expect(keyRequired(enabled(), "https://autre.exemple.fr/v1")).toBe(true);
    // Une requête ou un fragment, même vide, font une autre adresse : le moteur la refuserait.
    expect(keyRequired(enabled(), "https://modeles.exemple.fr/v1?")).toBe(true);
    expect(keyRequired(enabled(), "https://modeles.exemple.fr/v1#")).toBe(true);
    // La même adresse écrite autrement : le moteur la range à l'identique, la clé rangée la sert.
    for (const same of ["https://modeles.exemple.fr/v1/", "HTTPS://Modeles.Exemple.FR/v1", "https://modeles.exemple.fr:443/v1"]) {
      expect(keyRequired(enabled(), same), same).toBe(false);
    }
    // Deux adresses illisibles se comparent telles quelles.
    const odd = enabled({ config: { ...CONFIG, service: { ...CONFIG.service, baseUrl: "pas une adresse" } } });
    expect(keyRequired(odd, " pas une adresse ")).toBe(false);
    expect(keyRequired(odd, "pas une adresse/")).toBe(true);
    expect(keyRequired(enabled({ hasKey: false }), "https://modeles.exemple.fr/v1")).toBe(true);
    expect(keyRequired({ ...NO_DIGEST, available: true }, "https://modeles.exemple.fr/v1")).toBe(true);
    // Une clé rangée sans réglages : rien ne dit pour quelle adresse.
    expect(keyRequired(enabled({ config: null }), "https://modeles.exemple.fr/v1")).toBe(true);
  });

  it("un champ de clé vide part `null`, pour garder la clé rangée", () => {
    expect(keyToSend("")).toBeNull();
    expect(keyToSend("   ")).toBeNull();
    expect(keyToSend(" abc ")).toBe("abc");
  });

  it("chaque étape dit ce qui la retient", () => {
    const off = { ...NO_DIGEST, available: true };
    expect(SETUP_STEPS).toHaveLength(6);
    expect(stepBlocker(0, draft({ consent: false }), "", off, ready)).toBe("Cochez la case pour continuer.");
    expect(stepBlocker(0, draft(), "", off, ready)).toBeNull();

    expect(stepBlocker(1, draft({ baseUrl: " " }), "k", off, ready)).toBe("Saisissez l’adresse du service.");
    expect(stepBlocker(1, draft(), " ", off, ready)).toBe("Saisissez la clé du service.");
    expect(stepBlocker(1, draft({ model: "" }), "k", off, ready)).toBe("Choisissez ou saisissez un modèle.");
    expect(stepBlocker(1, draft(), "k", off, ready)).toBeNull();
    // Le téléchargement n'est pas attendu pour quitter l'étape du service.
    expect(stepBlocker(1, draft(), "k", off, NO_ENGINE)).toBeNull();
    const unsupported: DigestEngine = { ...NO_ENGINE, state: { supported: false, version: "", size: 0, installed: false } };
    expect(stepBlocker(1, draft(), "k", off, unsupported)).toMatch(/^Ce système n’a pas de moteur de synthèse/);
    // La clé rangée suffit tant que l'adresse est la sienne.
    expect(stepBlocker(1, draft({ baseUrl: CONFIG.service.baseUrl }), "", enabled(), ready)).toBeNull();
    expect(stepBlocker(1, draft({ baseUrl: "https://autre.exemple.fr" }), "", enabled(), ready)).toBe("Saisissez la clé du service.");

    expect(stepBlocker(2, draft({ rooms: [] }), "k", off, ready)).toBe("Cochez au moins un canal.");
    expect(stepBlocker(2, draft({ rooms: [], scope: "all" }), "k", off, ready)).toBeNull();
    expect(stepBlocker(3, draft(), "k", off, ready)).toBeNull();
    expect(stepBlocker(4, draft({ brief: "  " }), "k", off, ready)).toMatch(/^Écrivez la consigne/);
    expect(stepBlocker(4, draft({ brief: "x".repeat(BRIEF_MAX) }), "k", off, ready)).toBeNull();
    expect(stepBlocker(4, draft({ brief: "x".repeat(BRIEF_MAX + 1) }), "k", off, ready)).toBe("La consigne dépasse 8000 caractères.");
    expect(briefBlocker(draft({ brief: "x".repeat(BRIEF_MAX + 1) }))).toBe("La consigne dépasse 8000 caractères.");

    expect(stepBlocker(5, draft(), "k", off, ready)).toBeNull();
    expect(stepBlocker(5, draft(), "k", off, NO_ENGINE)).toMatch(/^Le moteur de synthèse n’est pas encore téléchargé/);
    const absent: DigestEngine = { ...NO_ENGINE, state: { supported: true, version: "1.0.0", size: 1, installed: false } };
    expect(stepBlocker(5, draft(), "k", off, absent)).toMatch(/^Le moteur de synthèse n’est pas encore téléchargé/);
  });

  it("ce que le moteur refuserait du service est dit dès sa saisie, pas à « Activer »", () => {
    const off = { ...NO_DIGEST, available: true };
    const service = (over: Partial<DigestDraft>, key = "cle") => serviceBlocker(draft(over), key, off);
    // Témoin : la saisie ordinaire passe.
    expect(service({})).toBeNull();
    // checked_url
    expect(service({ baseUrl: "modeles.exemple.fr" })).toMatch(/^L’adresse du service est illisible/);
    expect(service({ baseUrl: "http://modeles.exemple.fr" })).toBe("L’adresse du service doit commencer par https://.");
    for (const baseUrl of [
      "https://agent@modeles.exemple.fr",
      "https://agent:secret@modeles.exemple.fr",
      "https://:secret@modeles.exemple.fr",
      "https://modeles.exemple.fr/v1?x=1",
      "https://modeles.exemple.fr/v1/?",
      "https://modeles.exemple.fr/v1#x",
      "https://modeles.exemple.fr/v1#",
    ]) {
      expect(service({ baseUrl }), baseUrl).toMatch(/ni identifiant, ni requête .*, ni fragment/);
    }
    const path = (n: number) => `https://modeles.exemple.fr/${"a".repeat(n)}`;
    expect(service({ baseUrl: path(2048 - 27) })).toBeNull();
    expect(service({ baseUrl: path(2049 - 27) })).toBe("L’adresse du service dépasse 2048 caractères.");
    // Comptée une fois encodée, comme le moteur la range : « é » y pèse six caractères.
    expect(service({ baseUrl: `https://modeles.exemple.fr/${"é".repeat(400)}` })).toBe("L’adresse du service dépasse 2048 caractères.");
    // checked_key
    expect(service({}, "cle secrete")).toBe("La clé du service contient une espace ou un caractère invisible.");
    expect(service({}, "cle\u200bsecrete")).toBe("La clé du service contient une espace ou un caractère invisible.");
    expect(service({}, "  cle  ")).toBeNull();
    expect(service({}, "k".repeat(512))).toBeNull();
    expect(service({}, "k".repeat(513))).toBe("La clé du service dépasse 512 caractères.");
    expect(service({}, "😀".repeat(512))).toBeNull();
    // check_model
    expect(service({ model: "modele essai" })).toBe("Le nom du modèle contient une espace ou un caractère invisible.");
    expect(service({ model: "modele\u202eessai" })).toBe("Le nom du modèle contient une espace ou un caractère invisible.");
    expect(service({ model: "m".repeat(200) })).toBeNull();
    expect(service({ model: "m".repeat(201) })).toBe("Le nom du modèle dépasse 200 caractères.");
    // L'adresse passe avant la clé, la clé avant le modèle : un refus à la fois, dans l'ordre des champs.
    expect(service({ baseUrl: "  " })).toBe("Saisissez l’adresse du service.");
    expect(service({ baseUrl: "http://x.fr", model: "" }, "")).toMatch(/https/);
    expect(service({ model: "" }, "")).toBe("Saisissez la clé du service.");
  });

  it("la consigne et l'heure, comme le moteur les relit", () => {
    // La borne se compte en caractères : un emoji vaut un, pas deux.
    expect(chars("😀é")).toBe(2);
    expect(briefBlocker(draft({ brief: "😀".repeat(4001) }))).toBeNull();
    expect(briefBlocker(draft({ brief: "😀".repeat(8000) }))).toBeNull();
    expect(briefBlocker(draft({ brief: "😀".repeat(8001) }))).toBe("La consigne dépasse 8000 caractères.");
    // Une consigne sans rien de visible est vide pour le moteur.
    expect(briefBlocker(draft({ brief: "\u200b\u00a0\n" }))).toMatch(/^Écrivez la consigne/);
    for (const at of ["", "7:30", "24:00", "12:60", "12h30", "12:30:00"]) {
      expect(scheduleBlocker(draft({ schedule: { kind: "daily", at } })), at).toBe("Choisissez l’heure de la synthèse.");
    }
    for (const at of ["00:00", "07:30", "23:59"]) expect(scheduleBlocker(draft({ schedule: { kind: "daily", at } })), at).toBeNull();
    expect(scheduleBlocker(draft({ schedule: { kind: "manual" } }))).toBeNull();
    // L'heure retient « Activer », dans l'assistant.
    const off = { ...NO_DIGEST, available: true };
    expect(stepBlocker(5, draft({ schedule: { kind: "daily", at: "" } }), "k", off, ready)).toBe("Choisissez l’heure de la synthèse.");
  });

  it("l'assistant rouvert après l'étape du service n'a plus la clé : « Activer » la demande, et dit où", () => {
    const off = { ...NO_DIGEST, available: true };
    expect(stepBlocker(5, draft(), "", off, ready)).toBe("Saisissez la clé du service, à l’étape 2.");
    expect(stepBlocker(5, draft(), "cle", off, ready)).toBeNull();
    // Hors de l'assistant, pas d'étape à nommer.
    expect(keyBlocker("", off, "https://modeles.exemple.fr")).toBe("Saisissez la clé du service.");
    // La clé rangée pour cette adresse suffit.
    expect(stepBlocker(5, draft({ baseUrl: CONFIG.service.baseUrl }), "", enabled(), ready)).toBeNull();
  });

  it("un canal quitté sort des canaux cochés ; la liste des canaux pas encore reçue, rien n'est retiré", () => {
    const channels = [channel("a", "team"), channel("b", "team", { invited: true })];
    expect(joinedRooms(["a", "b", "parti"], channels)).toEqual(["a"]);
    expect(joinedRooms(["a", "b", "parti"], [])).toEqual(["a", "b", "parti"]);
  });

  it("ce dont l'essai dépend : tout ce que la demande emporte, rythme et réponses compris ; pas l'étape ni le consentement", () => {
    const base = draft({ rooms: ["a"] });
    const same = (over: Partial<DigestDraft>) => trialInputs({ ...base, ...over }) === trialInputs(base);
    for (const over of [
      { baseUrl: "https://autre.exemple.fr" },
      { model: "autre" },
      { rooms: ["a", "b"] },
      { scope: "all" as const },
      { brief: "Autre consigne." },
      { schedule: { kind: "daily" as const, at: "07:30" } },
      { answers: { ...NO_ANSWERS, role: "Juriste" } },
    ]) {
      expect(same(over), JSON.stringify(over)).toBe(false);
    }
    expect(trialInputs({ ...base, scope: "all", includeDirect: true })).not.toBe(trialInputs({ ...base, scope: "all" }));
    for (const over of [{ step: 3 }, { consent: false }, { briefEdited: true }]) {
      expect(same(over), JSON.stringify(over)).toBe(true);
    }
  });

  it("une clé tapée puis effacée par un changement d'adresse est exigée, même pour l'adresse de la clé rangée", () => {
    const kept = draft({ baseUrl: CONFIG.service.baseUrl });
    expect(serviceBlocker(kept, "", enabled())).toBeNull();
    expect(serviceBlocker(kept, "", enabled(), true)).toBe("Saisissez la clé du service.");
    expect(serviceBlocker(kept, "cle", enabled(), true)).toBeNull();
    expect(stepBlocker(1, kept, "", enabled(), ready, true)).toBe("Saisissez la clé du service.");
    expect(stepBlocker(5, kept, "", enabled(), ready, true)).toBe("Saisissez la clé du service, à l’étape 2.");
    expect(keyBlocker("", enabled(), CONFIG.service.baseUrl, "", true)).toBe("Saisissez la clé du service.");
    expect(keyBlocker("", enabled(), CONFIG.service.baseUrl)).toBeNull();
  });

  it("les réglages savent s'ils ont changé, sans compter la bannière que la page n'envoie jamais ni un canal quitté", () => {
    const channels = [channel("a", "team"), channel("b", "team")];
    const same = draftFromConfig(CONFIG);
    expect(draftChanged(same, CONFIG, channels)).toBe(false);
    expect(draftChanged({ ...same, model: "autre" }, CONFIG, channels)).toBe(true);
    expect(draftChanged({ ...same, schedule: { kind: "manual" } }, CONFIG, channels)).toBe(true);
    expect(draftChanged({ ...same, rooms: ["a"] }, CONFIG, channels)).toBe(true);
    expect(draftChanged({ ...same, brief: "Autre consigne." }, CONFIG, channels)).toBe(true);
    // « b » quitté : le brouillon ouvert sans lui n'est pas un changement de l'agent.
    expect(draftChanged({ ...same, rooms: ["a"] }, CONFIG, [channel("a", "team")])).toBe(false);
    expect(draftChanged(same, CONFIG, [channel("a", "team")])).toBe(true);
  });

  it("les modèles reçus : des noms, sans doublon, bornés ; autre chose qu'une liste est une erreur", () => {
    expect(checkedModels(["a", "b", "a", "", "  ", 3, null, "\u200b"])).toEqual(["a", "b"]);
    expect(() => checkedModels({ data: [] })).toThrow("réponse du moteur illisible.");
    expect(() => checkedModels(null)).toThrow("réponse du moteur illisible.");
    const many = checkedModels(Array.from({ length: 500 }, (_, i) => `modele-${i}`));
    expect(many).toHaveLength(200);
    // Un nom que le moteur refuserait est écarté, pas coupé : coupé, il ne nommerait plus un modèle du service.
    expect(checkedModels(["x".repeat(5_000), "a".repeat(201), "Llama 3 70B", " b ", "m\u202eodele"])).toEqual([]);
    expect(checkedModels(["a".repeat(200), "😀".repeat(200)])).toEqual(["a".repeat(200), "😀".repeat(200)]);
  });

  it("l'avancée du téléchargement, de 0 à 100, inconnue sans taille", () => {
    expect(downloadPercent(0, 200)).toBe(0);
    expect(downloadPercent(51, 200)).toBe(25);
    expect(downloadPercent(200, 200)).toBe(100);
    expect(downloadPercent(300, 200)).toBe(100);
    expect(downloadPercent(10, 0)).toBeNull();
    expect(megabytes(96_000_000)).toBe("96\u00a0Mo");
    expect(megabytes(10)).toBe("1\u00a0Mo");
  });

  it("les canaux, regroupés comme la barre latérale : par équipe, hors équipe, puis conversations privées", () => {
    const groups = channelGroups(
      [team("t1", "Direction"), team("t2", "Atlas"), team("t3", "Équipe vide")],
      [
        channel("zebre", "team", { teamIds: ["t1"] }),
        channel("annonces", "forum", { teamIds: ["t1"] }),
        channel("partage", "team", { teamIds: ["t1", "t2"] }),
        channel("atlas-dev", "invite", { teamIds: ["t2"] }),
        channel("orphelin", "team"),
        channel("Marie", "dm"),
        channel("Astreinte", "group", { teamIds: ["t1"] }),
        channel("invitation", "team", { teamIds: ["t1"], invited: true }),
      ],
    );
    expect(groups.map((g) => [g.label, g.channels.map((c) => c.id)])).toEqual([
      ["Direction", ["annonces", "partage", "zebre"]],
      ["Atlas", ["atlas-dev"]],
      ["Autres canaux", ["orphelin"]],
      ["Conversations privées", ["Astreinte", "Marie"]],
    ]);
    // Sans équipe, les canaux sont « Mes canaux », comme dans la barre latérale.
    expect(channelGroups([], [channel("seul", "team")]).map((g) => g.label)).toEqual(["Mes canaux"]);
  });
});
