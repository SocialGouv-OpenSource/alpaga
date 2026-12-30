// Assistant et réglages de la Synthèse (#1023) : le brouillon, les réglages qu'il donne au moteur,
// ce qui retient « Vérifier » et « Essayer » sans clé confirmée, ce qui retient une étape, et les
// canaux proposés d'après le moteur, regroupés comme la barre latérale.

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
  draftModel,
  admittedRooms,
  keptRooms,
  keyBlocker,
  matchingModels,
  megabytes,
  newDraft,
  NO_ENGINE,
  offeredChannels,
  sameAddress,
  scheduleBlocker,
  serviceBlocker,
  scopeBlocker,
  SETUP_STEPS,
  sameStored,
  shownRooms,
  stepBlocker,
  trialBlocker,
  trialInputs,
  unadmittedSummary,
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
/** Les salons rejoints comme le moteur les juge : « a » et « b » lisibles. */
const JOINED: DigestState["joinedRooms"] = [
  { roomId: "a", exclusion: null },
  { roomId: "b", exclusion: null },
];
const enabled = (over: Partial<DigestState> = {}): DigestState => ({
  ...NO_DIGEST,
  available: true,
  enabled: true,
  hasKey: true,
  config: CONFIG,
  joinedRooms: JOINED,
  ...over,
});
const OFF: DigestState = { ...NO_DIGEST, available: true, joinedRooms: [{ roomId: "a", exclusion: null }] };
const ready: DigestEngine = { ...NO_ENGINE, state: { supported: true, version: "1.0.0", size: 96_000_000, installed: true } };
const draft = (over: Partial<DigestDraft> = {}): DigestDraft => ({
  ...newDraft([channel("a", "team")], OFF),
  consent: true,
  baseUrl: "https://modeles.exemple.fr",
  model: "modele",
  ...over,
});

describe("brouillon de la Synthèse (#1023)", () => {
  it("un assistant neuf pré-coche les canaux d'équipe et les forums que le moteur dit lisibles, rien d'autre", () => {
    const channels = [
      channel("equipe", "team"),
      channel("forum", "forum"),
      channel("prive", "invite"),
      channel("direct", "dm"),
      channel("groupe", "group"),
      channel("externe", "team"),
      channel("inconnu", "team"),
      channel("invitation", "team", { invited: true }),
    ];
    const digest: DigestState = {
      ...NO_DIGEST,
      available: true,
      joinedRooms: [
        { roomId: "equipe", exclusion: null },
        { roomId: "forum", exclusion: null },
        { roomId: "prive", exclusion: null },
        { roomId: "direct", exclusion: "direct" },
        { roomId: "groupe", exclusion: null },
        { roomId: "externe", exclusion: "external" },
        // « inconnu » n'est pas dans joinedRooms : le moteur ne le dit pas lisible.
      ],
    };
    const fresh = newDraft(channels, digest);
    expect(fresh.rooms).toEqual(["equipe", "forum"]);
    expect(fresh).toMatchObject({ step: 0, consent: false, scope: "selected", schedule: { kind: "manual" } });
    expect(fresh).not.toHaveProperty("includeDirect");
    expect(fresh.brief).toBe(buildBrief(NO_ANSWERS));
    // Sans état du moteur sur les salons, rien n'est pré-coché : la page ne juge pas à sa place.
    expect(newDraft(channels, { ...NO_DIGEST, available: true }).rooms).toEqual([]);
  });

  it("le brouillon des réglages reprend ce que le moteur garde", () => {
    expect(draftFromConfig(CONFIG)).toMatchObject({
      baseUrl: "https://modeles.exemple.fr/v1",
      model: null,
      scope: "selected",
      rooms: ["a", "b"],
      brief: "Ma consigne.",
      briefEdited: true,
      schedule: { kind: "every", hours: 2 },
    });
    const all = draftFromConfig({ ...CONFIG, scope: { kind: "all", rooms: ["a"], dismissed: ["b"] } });
    expect(all).toMatchObject({ scope: "all", rooms: [] });
    expect(all).not.toHaveProperty("includeDirect");
  });

  it("les réglages confiés au moteur : adresse et modèle sans espaces autour, jamais de bannière, l'effort rangé gardé", () => {
    const config = draftConfig({ ...draftFromConfig(CONFIG), baseUrl: "  https://autre.exemple.fr ", model: " m2 " }, CONFIG);
    expect(config.service).toEqual({ baseUrl: "https://autre.exemple.fr", model: "m2", effort: "high" });
    expect(config.banner).toBe(false);
    expect(config.scope).toEqual({ kind: "selected", rooms: ["a", "b"] });
    expect(config.answers).toEqual(CONFIG.answers);
    // Rien de rangé : pas d'effort.
    expect(draftConfig(draft(), null).service.effort).toBeNull();
  });

  it("les réglages envoyés et ceux rangés se comparent comme le moteur les range : adresse, canaux en ensemble, tout le reste", () => {
    // Rangés par une page : la bannière n'a pas de réglage, elle part toujours à false.
    const kept: DigestConfig = { ...CONFIG, banner: false };
    const sent = draftConfig(draftFromConfig(kept), kept);
    expect(sameStored(sent, kept)).toBe(true);
    // Une barre en fin d'adresse, des canaux dans un autre ordre : les mêmes.
    expect(sameStored({ ...sent, service: { ...sent.service, baseUrl: `${kept.service.baseUrl}/` }, scope: { kind: "selected", rooms: ["b", "a"] } }, kept)).toBe(true);
    // « Tous » au passage : les canaux montrés, que le moteur range triés, sans canal écarté.
    const all: DigestConfig = { ...kept, scope: { kind: "all", rooms: ["a", "b"], dismissed: [] } };
    expect(sameStored({ ...sent, scope: { kind: "all", rooms: ["b", "a"] } }, all)).toBe(true);
    // Les réponses et le rythme, leurs champs dans l'ordre inverse : les mêmes. Un champ de différence : pas les mêmes.
    const reversed = <T extends object>(value: T): T => Object.fromEntries(Object.entries(value).reverse()) as T;
    expect(sameStored({ ...sent, answers: reversed(sent.answers), schedule: reversed(sent.schedule) }, kept)).toBe(true);
    expect(sameStored({ ...sent, answers: reversed({ ...sent.answers, grouping: "channel" }) }, kept)).toBe(false);
    expect(sameStored({ ...sent, schedule: reversed({ kind: "every", hours: 4 }) }, kept)).toBe(false);
    // Chaque réponse, et l'heure du rythme quotidien, compte ; l'ordre des choix aussi, que le moteur garde.
    const answers = { ...sent.answers, matters: ["Décisions", "Échéances"], ignore: ["Bavardages", "Annonces"] };
    const kept2: DigestConfig = { ...kept, answers, schedule: { kind: "daily", at: "08:30" } };
    const sent2 = draftConfig(draftFromConfig(kept2), kept2);
    expect(sameStored(sent2, kept2)).toBe(true);
    const changes: [string, Partial<DigestConfig>][] = [
      ["matters", { answers: { ...answers, matters: ["Décisions"] } }],
      ["ordre de matters", { answers: { ...answers, matters: ["Échéances", "Décisions"] } }],
      ["ordre de ignore", { answers: { ...answers, ignore: ["Annonces", "Bavardages"] } }],
      ["model", { service: { ...sent2.service, model: "autre-modele" } }],
      ["mattersMore", { answers: { ...answers, mattersMore: "Les incidents" } }],
      ["ignore", { answers: { ...answers, ignore: ["Bavardages"] } }],
      ["ignoreMore", { answers: { ...answers, ignoreMore: "Les blagues" } }],
      ["length", { answers: { ...answers, length: "detailed" } }],
      ["grouping", { answers: { ...answers, grouping: "channel" } }],
      ["at", { schedule: { kind: "daily", at: "09:00" } }],
    ];
    for (const [what, changed] of changes) {
      expect(sameStored({ ...sent2, ...changed }, kept2), what).toBe(false);
    }
    // Un canal, une réponse, la bannière ou l'effort de différence : pas les mêmes.
    expect(sameStored({ ...sent, scope: { kind: "selected", rooms: ["a"] } }, kept)).toBe(false);
    expect(sameStored({ ...sent, answers: { ...sent.answers, role: "Autre" } }, kept)).toBe(false);
    expect(sameStored({ ...sent, banner: true }, kept)).toBe(false);
    expect(sameStored({ ...sent, service: { ...sent.service, effort: null } }, kept)).toBe(false);
    expect(sameStored({ ...sent, scope: { kind: "all", rooms: ["a", "b"] } }, { ...all, scope: { kind: "all", rooms: ["a", "b"], dismissed: ["c"] } })).toBe(false);
  });

  it("« Tous » : les canaux montrés sont ceux de la barre latérale que le moteur dit lisibles, triés comme il les range", () => {
    const digest: DigestState = {
      ...OFF,
      joinedRooms: [
        { roomId: "b", exclusion: null },
        { roomId: "a", exclusion: null },
        { roomId: "x", exclusion: "external" },
        { roomId: "hors-barre", exclusion: null },
      ],
    };
    expect(shownRooms([channel("b", "forum"), channel("x", "team"), channel("a", "team")], digest)).toEqual(["a", "b"]);
    // Un message reçu remonte un canal dans la barre : la liste ne change pas.
    expect(shownRooms([channel("a", "team"), channel("b", "forum")], digest)).toEqual(shownRooms([channel("b", "forum"), channel("a", "team")], digest));
  });

  it("« Tous » : au passage, les canaux montrés par la fenêtre ; puis le scope rangé par le moteur, tel quel", () => {
    // Au passage depuis « choisis » (ou sans réglages) : ceux que la fenêtre a montrés, pas les cochés.
    expect(draftConfig(draft({ scope: "all", rooms: ["a"], allRooms: ["a", "b"] }), null).scope).toEqual({ kind: "all", rooms: ["a", "b"] });
    expect(draftConfig(draft({ scope: "all", rooms: ["a"], allRooms: ["b"] }), CONFIG).scope).toEqual({ kind: "all", rooms: ["b"] });
    // Déjà « Tous » : les listes du moteur repartent telles qu'il les a rendues, quoi que coche le brouillon.
    const kept: DigestConfig = { ...CONFIG, scope: { kind: "all", rooms: ["a", "c"], dismissed: ["b"] } };
    expect(draftConfig(draft({ scope: "all", rooms: ["z"] }), kept).scope).toEqual({ kind: "all", rooms: ["a", "c"], dismissed: ["b"] });
    // Revenu à « choisis » : les canaux cochés.
    expect(draftConfig(draft({ scope: "selected", rooms: ["a"] }), kept).scope).toEqual({ kind: "selected", rooms: ["a"] });
  });

  it("l'adresse saisie est-elle celle des réglages ? Comparée comme le moteur la range", () => {
    expect(sameAddress(enabled(), "https://modeles.exemple.fr/v1")).toBe(true);
    for (const same of ["https://modeles.exemple.fr/v1/", " https://modeles.exemple.fr/v1 ", "HTTPS://Modeles.Exemple.FR/v1", "https://modeles.exemple.fr:443/v1"]) {
      expect(sameAddress(enabled(), same), same).toBe(true);
    }
    for (const other of ["https://modeles.exemple.fr/v2", "https://modeles.exemple.fr/V1", "https://autre.exemple.fr/v1", "https://modeles.exemple.fr/v1?"]) {
      expect(sameAddress(enabled(), other), other).toBe(false);
    }
    // Sans réglages, aucune adresse n'est la leur.
    expect(sameAddress(enabled({ config: null }), "https://modeles.exemple.fr/v1")).toBe(false);
  });

  it("« Vérifier » et « Essayer » attendent la clé confirmée de l'adresse des réglages : une raison par cas", () => {
    const url = CONFIG.service.baseUrl;
    // Pas encore activée : la clé se saisit après « Activer ».
    expect(keyBlocker(OFF, url)).toMatch(/^La clé du service se saisit après «\u00a0Activer\u00a0»/);
    expect(keyBlocker(enabled({ config: null }), url)).toMatch(/^La clé du service se saisit après/);
    // Une autre adresse : la clé rangée ne la sert pas.
    expect(keyBlocker(enabled(), "https://autre.exemple.fr/v1")).toMatch(/^Cette adresse n’est pas encore enregistrée/);
    // La même écrite autrement n'en est pas une autre.
    expect(keyBlocker(enabled(), `${url}/`)).toBeNull();
    // La fenêtre de confirmation attend.
    expect(keyBlocker(enabled({ hasKey: false, pendingAddress: url }), url)).toBe(
      "Confirmez l’adresse et saisissez la clé dans la fenêtre qui s’est ouverte.",
    );
    // L'attente passe avant la clé encore confirmée : une nouvelle clé est demandée.
    expect(keyBlocker(enabled({ hasKey: true, pendingAddress: url }), url)).toBe(
      "Confirmez l’adresse et saisissez la clé dans la fenêtre qui s’est ouverte.",
    );
    // Aucune clé confirmée.
    expect(keyBlocker(enabled({ hasKey: false }), url)).toMatch(/^Aucune clé n’est confirmée pour cette adresse/);
    // Témoin : la clé confirmée pour cette adresse.
    expect(keyBlocker(enabled(), url)).toBeNull();
  });

  it("chaque étape dit ce qui la retient ; la clé n'en retient aucune", () => {
    expect(SETUP_STEPS).toHaveLength(6);
    expect(stepBlocker(0, draft({ consent: false }), ready, OFF)).toBe("Cochez la case pour continuer.");
    expect(stepBlocker(0, draft(), ready, OFF)).toBeNull();

    expect(stepBlocker(1, draft({ baseUrl: " " }), ready, OFF)).toBe("Saisissez l’adresse du service.");
    // Le modèle ne retient rien : le moteur le choisit à la confirmation de la clé (#1670).
    expect(stepBlocker(1, draft({ model: null }), ready, OFF)).toBeNull();
    // Sans clé nulle part : elle se saisit après « Activer », dans la fenêtre de confirmation.
    expect(stepBlocker(1, draft(), ready, OFF)).toBeNull();
    // Le téléchargement n'est pas attendu pour quitter l'étape du service.
    expect(stepBlocker(1, draft(), NO_ENGINE, OFF)).toBeNull();
    const unsupported: DigestEngine = { ...NO_ENGINE, state: { supported: false, version: "", size: 0, installed: false } };
    expect(stepBlocker(1, draft(), unsupported, OFF)).toMatch(/^Ce système n’a pas de moteur de synthèse \(iterion\)/);
    // Un système trop ancien pour le bac (#1316) : la raison du moteur, telle quelle.
    const tooOld: DigestEngine = { ...unsupported, state: { ...unsupported.state!, refusal: "Il faut Linux 6.7." } };
    expect(stepBlocker(1, draft(), tooOld, OFF)).toBe("Il faut Linux 6.7. La Synthèse ne peut pas être activée sur ce système.");

    expect(stepBlocker(2, draft({ rooms: [] }), ready, OFF)).toBe("Cochez au moins un canal.");
    expect(stepBlocker(2, draft({ rooms: [], scope: "all", allRooms: ["a"] }), ready, OFF)).toBeNull();
    // « Tous » sans canal montré : une liste vide, le moteur la lirait comme « les canaux admis à l'instant ».
    expect(stepBlocker(2, draft({ scope: "all", allRooms: [] }), ready, OFF)).toBe("Aucun canal ne peut être lu pour l’instant.");
    // Déjà « Tous » : le moteur garde ses listes, rien n'est renvoyé de la fenêtre.
    const keptAll: DigestConfig = { ...CONFIG, scope: { kind: "all", rooms: [], dismissed: [] } };
    expect(scopeBlocker(draft({ scope: "all", allRooms: [] }), keptAll)).toBeNull();
    expect(scopeBlocker(draft({ scope: "all", allRooms: [] }), CONFIG)).toBe("Aucun canal ne peut être lu pour l’instant.");
    expect(stepBlocker(3, draft(), ready, OFF)).toBeNull();
    expect(stepBlocker(4, draft({ brief: "  " }), ready, OFF)).toMatch(/^Écrivez la consigne/);
    expect(stepBlocker(4, draft({ brief: "x".repeat(BRIEF_MAX) }), ready, OFF)).toBeNull();
    expect(stepBlocker(4, draft({ brief: "x".repeat(BRIEF_MAX + 1) }), ready, OFF)).toBe("La consigne dépasse 8000 caractères.");
    expect(briefBlocker(draft({ brief: "x".repeat(BRIEF_MAX + 1) }))).toBe("La consigne dépasse 8000 caractères.");

    // « Activer » n'attend aucune clé.
    expect(stepBlocker(5, draft(), ready, OFF)).toBeNull();
    // Un canal quitté depuis l'étape des canaux a vidé le choix : « Activer » le dit, et où le refaire.
    expect(stepBlocker(5, draft({ scope: "all", allRooms: [] }), ready, OFF)).toBe(
      "Aucun canal ne peut être lu pour l’instant. Revenez à l’étape 3, «\u00a0Les canaux\u00a0».",
    );
    expect(stepBlocker(5, draft({ rooms: [] }), ready, OFF)).toBe("Cochez au moins un canal. Revenez à l’étape 3, «\u00a0Les canaux\u00a0».");
    expect(stepBlocker(5, draft(), NO_ENGINE, OFF)).toMatch(/^Le moteur de synthèse \(iterion\) n’est pas encore téléchargé/);
    const absent: DigestEngine = { ...NO_ENGINE, state: { supported: true, version: "1.0.0", size: 1, installed: false } };
    expect(stepBlocker(5, draft(), absent, OFF)).toMatch(/^Le moteur de synthèse \(iterion\) n’est pas encore téléchargé/);
  });

  it("ce que le moteur refuserait du service est dit dès sa saisie, pas à « Activer »", () => {
    const service = (over: Partial<DigestDraft>) => serviceBlocker(draft(over), OFF);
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
    // « https://modeles.exemple.fr/ » : 27 caractères ; la borne du moteur est 256.
    expect(service({ baseUrl: path(256 - 27) })).toBeNull();
    expect(service({ baseUrl: path(257 - 27) })).toBe("L’adresse du service dépasse 256 caractères.");
    // Comptée une fois encodée, comme le moteur la range : « é » y pèse six caractères.
    expect(service({ baseUrl: `https://modeles.exemple.fr/${"é".repeat(40)}` })).toBe("L’adresse du service dépasse 256 caractères.");
    // check_model
    expect(service({ model: "modele essai" })).toBe("Le nom du modèle contient une espace ou un caractère invisible.");
    expect(service({ model: "modele\u202eessai" })).toBe("Le nom du modèle contient une espace ou un caractère invisible.");
    expect(service({ model: "m".repeat(200) })).toBeNull();
    expect(service({ model: "m".repeat(201) })).toBe("Le nom du modèle dépasse 200 caractères.");
    // L'adresse passe avant le modèle : un refus à la fois, dans l'ordre des champs.
    expect(service({ baseUrl: "  " })).toBe("Saisissez l’adresse du service.");
    expect(service({ baseUrl: "http://x.fr", model: "" })).toMatch(/https/);
  });

  it("le modèle du brouillon : le saisi ; pas touché, celui rangé pour cette adresse, sinon celui que le moteur choisira (#1670)", () => {
    const open = draftFromConfig(CONFIG);
    expect(draftModel(open, CONFIG)).toBe("modele");
    expect(draftModel({ ...open, baseUrl: " https://modeles.exemple.fr/v1/ " }, CONFIG)).toBe("modele");
    // Une autre adresse n'a pas le modèle de la première ; revenu à elle, il revient aussi.
    expect(draftModel({ ...open, baseUrl: "https://autre.exemple.fr/v1" }, CONFIG)).toBe("");
    expect(draftModel(newDraft([], OFF), null)).toBe("");
    // Saisi, il vaut partout ; vidé, rien ne le remplace.
    expect(draftModel({ ...open, model: " m2 ", baseUrl: "https://autre.exemple.fr/v1" }, CONFIG)).toBe("m2");
    expect(draftModel({ ...open, model: "" }, CONFIG)).toBe("");
    // Le moteur a choisi pendant que la fenêtre était ouverte : ce n'est pas un changement de l'agent.
    const chosen: DigestConfig = { ...CONFIG, service: { ...CONFIG.service, model: "deepseek-v4" } };
    const unset: DigestConfig = { ...CONFIG, service: { ...CONFIG.service, model: "" } };
    expect(draftChanged(draftFromConfig(unset), chosen, enabled({ config: chosen }))).toBe(false);
    expect(draftConfig(draftFromConfig(unset), chosen).service.model).toBe("deepseek-v4");
  });

  it("un modèle est exigé une fois la clé confirmée pour l'adresse ; avant, le moteur le choisira (#1670)", () => {
    const unset: DigestConfig = { ...CONFIG, service: { ...CONFIG.service, model: "" } };
    const open = draftFromConfig(unset);
    const missing = "Choisissez ou saisissez un modèle.";
    expect(serviceBlocker(open, enabled({ config: unset }))).toBe(missing);
    expect(serviceBlocker({ ...open, model: "m" }, enabled({ config: unset }))).toBeNull();
    // Vidé par l'agent : le modèle rangé ne passe pas à sa place. Sa clé là, il ne se vide pas, même si une autre attend.
    const emptied = { ...draftFromConfig(CONFIG), model: " " };
    const pendingAddress = unset.service.baseUrl;
    expect(serviceBlocker(emptied, enabled())).toBe(missing);
    expect(serviceBlocker(emptied, enabled({ pendingAddress }))).toBe(missing);
    expect(serviceBlocker(emptied, enabled({ hasKey: false, pendingAddress }))).toBeNull();
    for (const [what, digest, baseUrl] of [
      ["clé en attente", enabled({ config: unset, hasKey: false, pendingAddress }), open.baseUrl],
      ["autre clé en attente", enabled({ config: unset, pendingAddress }), open.baseUrl],
      ["aucune clé", enabled({ config: unset, hasKey: false }), open.baseUrl],
      ["autre adresse", enabled(), "https://autre.exemple.fr"],
    ] as const) {
      expect(serviceBlocker({ ...open, baseUrl }, digest), what).toBeNull();
    }
    // « Essayer » attend la clé, puis le modèle.
    expect(trialBlocker(open, enabled({ config: unset, hasKey: false }))).toMatch(/^Aucune clé n’est confirmée/);
    expect(trialBlocker(open, enabled({ config: unset }))).toBe(missing);
    expect(trialBlocker(draftFromConfig(CONFIG), enabled())).toBeNull();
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
    expect(stepBlocker(5, draft({ schedule: { kind: "daily", at: "" } }), ready, OFF)).toBe("Choisissez l’heure de la synthèse.");
  });

  it("les canaux que la synthèse peut lire : ceux que le moteur dit lisibles, et rien d'autre", () => {
    const digest: DigestState = {
      ...NO_DIGEST,
      joinedRooms: [
        { roomId: "a", exclusion: null },
        { roomId: "d", exclusion: "direct" },
        { roomId: "e", exclusion: "external" },
        { roomId: "u", exclusion: "unknownRule" },
      ],
    };
    expect([...admittedRooms(digest)]).toEqual(["a"]);
    // Un canal exclu, ou absent de joinedRooms (quitté, invitation), sort des canaux cochés.
    expect(keptRooms(["a", "d", "e", "u", "parti"], digest)).toEqual(["a"]);
    expect(keptRooms(["a"], NO_DIGEST)).toEqual([]);
    const channels = [channel("a", "team"), channel("d", "dm"), channel("e", "team"), channel("absent", "team")];
    expect(offeredChannels(channels, digest).map((c) => c.id)).toEqual(["a"]);
  });

  it("ce que la liste ne propose pas, compté par raison, au singulier et au pluriel", () => {
    expect(unadmittedSummary(enabled())).toBeNull();
    expect(unadmittedSummary(NO_DIGEST)).toBeNull();
    const digest: DigestState = {
      ...NO_DIGEST,
      joinedRooms: [
        { roomId: "a", exclusion: null },
        { roomId: "d1", exclusion: "direct" },
        { roomId: "d2", exclusion: "direct" },
        { roomId: "e", exclusion: "external" },
        { roomId: "u1", exclusion: "unknownRule" },
        { roomId: "u2", exclusion: "unknownRule" },
        { roomId: "s", exclusion: "space" },
      ],
    };
    expect(unadmittedSummary(digest)).toBe(
      "Non proposés, la synthèse ne les lit pas\u00a0: 2 messages directs, 1 salon ouvert aux externes, 2 salons à la règle d’accès pas encore connue, 1 espace.",
    );
    expect(unadmittedSummary({ ...NO_DIGEST, joinedRooms: [{ roomId: "e1", exclusion: "external" }, { roomId: "e2", exclusion: "external" }] })).toBe(
      "Non proposés, la synthèse ne les lit pas\u00a0: 2 salons ouverts aux externes.",
    );
  });

  it("ce dont l'essai dépend : tout ce que la demande emporte, rythme et réponses compris ; pas l'étape ni le consentement", () => {
    const base = draft({ rooms: ["a"] });
    const same = (over: Partial<DigestDraft>) => trialInputs({ ...base, ...over }) === trialInputs(base);
    for (const over of [
      { baseUrl: "https://autre.exemple.fr" },
      { model: "autre" },
      { model: null },
      { rooms: ["a", "b"] },
      { scope: "all" as const },
      { brief: "Autre consigne." },
      { schedule: { kind: "daily" as const, at: "07:30" } },
      { answers: { ...NO_ANSWERS, role: "Juriste" } },
    ]) {
      expect(same(over), JSON.stringify(over)).toBe(false);
    }
    for (const over of [{ step: 3 }, { consent: false }, { briefEdited: true }]) {
      expect(same(over), JSON.stringify(over)).toBe(true);
    }
  });

  it("les réglages savent s'ils ont changé, sans compter la bannière que la page n'envoie jamais ni un canal que la synthèse ne lit plus", () => {
    const same = draftFromConfig(CONFIG);
    expect(draftChanged(same, CONFIG, enabled())).toBe(false);
    expect(draftChanged({ ...same, model: "autre" }, CONFIG, enabled())).toBe(true);
    expect(draftChanged({ ...same, schedule: { kind: "manual" } }, CONFIG, enabled())).toBe(true);
    expect(draftChanged({ ...same, rooms: ["a"] }, CONFIG, enabled())).toBe(true);
    expect(draftChanged({ ...same, brief: "Autre consigne." }, CONFIG, enabled())).toBe(true);
    // « b » quitté, ou exclu par le moteur : le brouillon ouvert sans lui n'est pas un changement de l'agent.
    for (const joinedRooms of [
      [{ roomId: "a", exclusion: null }],
      [
        { roomId: "a", exclusion: null },
        { roomId: "b", exclusion: "external" as const },
      ],
    ]) {
      const digest = enabled({ joinedRooms });
      expect(draftChanged({ ...same, rooms: ["a"] }, CONFIG, digest)).toBe(false);
      expect(draftChanged(same, CONFIG, digest)).toBe(true);
    }
    // « Tous » rangé : le brouillon « Tous » n'a pas changé, même si le moteur a ajouté un canal depuis.
    const all: DigestConfig = { ...CONFIG, scope: { kind: "all", rooms: ["a", "b"], dismissed: [] } };
    expect(draftChanged(draftFromConfig(all), all, enabled({ config: all }))).toBe(false);
    expect(draftChanged({ ...draftFromConfig(all), scope: "selected", rooms: ["a"] }, all, enabled({ config: all }))).toBe(true);
  });

  it("les modèles reçus : des noms, sans doublon, bornés ; autre chose qu'une liste est une erreur", () => {
    const offer = (ids: unknown[], suggested: unknown = null) => ({ models: ids.map((id) => ({ id, tools: null })), suggested });
    const names = (ids: unknown[]) => checkedModels(offer(ids)).models.map((model) => model.id);
    expect(names(["a", "b", "a", "", "  ", 3, null, "\u200b"])).toEqual(["a", "b"]);
    // Une réponse abîmée : ce qui n'est pas un modèle est laissé.
    expect(checkedModels({ models: [null, "a", 3, { tools: true }, { id: "b", tools: "oui" }] })).toEqual({
      models: [{ id: "b", tools: null }],
      suggested: null,
    });
    for (const reply of [{ data: [] }, null, undefined, ["a"], "a"]) {
      expect(() => checkedModels(reply)).toThrow("réponse du moteur illisible.");
    }
    expect(names(Array.from({ length: 1500 }, (_, i) => `modele-${i}`))).toHaveLength(1000);
    // Ce que le service en dit, et le modèle conseillé, relus eux aussi.
    expect(checkedModels({ models: [{ id: "a", tools: true }, { id: "b", tools: false }], suggested: "a" })).toEqual({
      models: [
        { id: "a", tools: true },
        { id: "b", tools: false },
      ],
      suggested: "a",
    });
    for (const suggested of ["", " a", "m\u202eodele", 3, undefined]) {
      expect(checkedModels(offer(["a"], suggested)).suggested, JSON.stringify(suggested)).toBeNull();
    }
    // Un nom que le moteur refuserait est écarté, pas coupé : coupé, il ne nommerait plus un modèle du service.
    expect(names(["x".repeat(5_000), "a".repeat(201), "Llama 3 70B", " b ", "m\u202eodele"])).toEqual([]);
    expect(names(["a".repeat(200), "😀".repeat(200)])).toEqual(["a".repeat(200), "😀".repeat(200)]);
  });

  it("chercher un modèle : chaque mot de la saisie, sans casse ni accent, dans l'ordre du service (#1670)", () => {
    const models = ["mistral-large", "DeepSeek-V4-Pro", "deepseek-v4-flash", "modèle-été"].map((id) => ({ id, tools: null }));
    const found = (query: string) => matchingModels(models, query).map((model) => model.id);
    expect(found("")).toHaveLength(4);
    expect(found("  ")).toHaveLength(4);
    expect(found("deepseek")).toEqual(["DeepSeek-V4-Pro", "deepseek-v4-flash"]);
    expect(found("pro  DEEPSEEK")).toEqual(["DeepSeek-V4-Pro"]);
    expect(found("modele ete")).toEqual(["modèle-été"]);
    expect(found("gpt")).toEqual([]);
    // Une saisie n'est pas un motif.
    expect(found(".*")).toEqual([]);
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
