// @vitest-environment jsdom
// La démo `?synthese-assistant` (#1023) tient le contrat du moteur : rien d'activé au départ,
// aucune clé reçue de la page, toute adresse nouvelle confirmée par la fenêtre (simulée), les
// refus dits par une phrase, les canaux jugés par le moteur, la synthèse d'essai bornée aux
// canaux lus, et le téléchargement qui annonce son avancée.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Backend, BackendEvents, DigestConfig, DigestConfigSent, DigestState, EngineProgress } from "./types";

vi.hoisted(() => {
  window.history.replaceState(null, "", "/?synthese-assistant");
});

const { createDemoBackend } = await import("./demo");

/** La phrase du moteur sans clé confirmée pour l'adresse (`run.rs`). */
const NO_CONFIRMED_KEY =
  "Aucune clé n'est confirmée pour cette adresse\u00a0: confirmez l'adresse et saisissez la clé dans la fenêtre de confirmation.";

const config = (over: Partial<DigestConfigSent> = {}): DigestConfigSent => ({
  service: { baseUrl: "https://modeles.exemple.fr", model: "modele-rapide", effort: null },
  scope: { kind: "selected", rooms: ["atlas-dev", "dev-front"] },
  brief: "Consigne.",
  answers: { role: "", matters: [], mattersMore: "", ignore: [], ignoreMore: "", length: "short", grouping: "priority" },
  schedule: { kind: "manual" },
  banner: false,
  ...over,
} as DigestConfigSent);

/** Les états annoncés par l'événement `digest`. */
async function listen(backend: Backend): Promise<DigestState[]> {
  const events: DigestState[] = [];
  await backend.on(
    new Proxy({} as BackendEvents, {
      get: (_, name) => (name === "digest" ? (state: DigestState) => events.push(state) : () => {}),
    }),
  );
  return events;
}

/** Activée, l'adresse confirmée par la fenêtre simulée. */
async function confirmed(backend: Backend, over: Partial<DigestConfigSent> = {}): Promise<DigestState> {
  await reply(backend.digestConfigure(config(over)));
  return backend.digestState();
}

/** Attend la réponse de la démo, qui passe par une minuterie. */
async function reply<T>(promise: Promise<T>): Promise<T> {
  const settled = promise.then(
    (value) => ({ value }),
    (error: unknown) => ({ error }),
  );
  await vi.advanceTimersByTimeAsync(2_000);
  const outcome = await settled;
  if ("error" in outcome) throw outcome.error;
  return outcome.value;
}

describe("démo ?synthese-assistant (#1023)", () => {
  beforeEach(() => vi.useFakeTimers({ toFake: ["setTimeout"] }));
  afterEach(() => vi.useRealTimers());

  it("proposée, pas activée, moteur de synthèse à télécharger", async () => {
    const backend = createDemoBackend();
    expect(await backend.digestState()).toMatchObject({ available: true, enabled: false, hasKey: false, config: null, entries: [] });
    expect(await backend.iterionState()).toEqual({ supported: true, version: "0.0.0-demo", size: 96_000_000, installed: false });
    await expect(backend.digestPreview(config())).rejects.toThrow("le moteur de synthèse n’est pas téléchargé.");
  });

  it("le téléchargement annonce son avancée, puis le moteur est là", async () => {
    const backend = createDemoBackend();
    const seen: EngineProgress[] = [];
    await backend.on(
      new Proxy({} as BackendEvents, {
        get: (_, name) => (name === "iterionProgress" ? (progress: EngineProgress) => seen.push(progress) : () => {}),
      }),
    );
    const engine = await reply(backend.iterionInstall());
    expect(engine.installed).toBe(true);
    expect(seen.map((p) => (p.downloaded * 100) / p.total)).toEqual([25, 50, 75, 100]);
    expect((await backend.iterionState()).installed).toBe(true);
  });

  it("activer range les réglages, l'adresse attend la fenêtre de confirmation, puis la décision apporte la clé", async () => {
    const backend = createDemoBackend();
    const events = await listen(backend);
    const asked = backend.digestConfigure(config());
    await vi.advanceTimersByTimeAsync(300);
    const state = await asked;
    // Enregistrée, sans clé : l'adresse attend la fenêtre.
    expect(state).toMatchObject({ enabled: true, hasKey: false, pendingAddress: "https://modeles.exemple.fr", config: config() });
    expect(events).toEqual([state]);
    // Ni modèles, ni aperçu, avant la décision : la phrase du moteur.
    await expect(reply(backend.digestModels("https://modeles.exemple.fr", ""))).rejects.toThrow(NO_CONFIRMED_KEY);
    // La fenêtre simulée décide seule : la clé confirmée sert l'adresse, et c'est annoncé.
    await vi.advanceTimersByTimeAsync(1_000);
    expect(events[events.length - 1]).toMatchObject({ enabled: true, hasKey: true, pendingAddress: null });
    expect(await backend.digestState()).toEqual(events[events.length - 1]);
    const { models } = await reply(backend.digestModels("https://modeles.exemple.fr", ""));
    expect(models.map((model) => model.id)).toEqual([
      "modele-de-demonstration",
      "modele-rapide",
      "modele-approfondi",
      "modele-ancien",
      "deepseek-v3.2",
      "deepseek-v4-pro",
    ]);

    // La même adresse : rien n'attend. Un chemin de plus : l'adresse attend de nouveau, sans clé.
    expect(await reply(backend.digestConfigure(config({ brief: "Autre." })))).toMatchObject({ hasKey: true, pendingAddress: null });
    const moved = config({ service: { baseUrl: "https://modeles.exemple.fr/v2", model: "modele-rapide", effort: null } });
    const waiting = backend.digestConfigure(moved);
    await vi.advanceTimersByTimeAsync(300);
    expect(await waiting).toMatchObject({ hasKey: false, pendingAddress: "https://modeles.exemple.fr/v2" });
    await expect(reply(backend.digestModels("https://modeles.exemple.fr/v2", ""))).rejects.toThrow(NO_CONFIRMED_KEY);

    // Désactiver efface tout : la clé confirmée ne sert plus, même revenue à l'adresse d'avant.
    const off = await reply(backend.digestDisable());
    expect(off).toMatchObject({ available: true, enabled: false, hasKey: false, pendingAddress: null, config: null, entries: [] });
    const again = backend.digestConfigure(config());
    await vi.advanceTimersByTimeAsync(300);
    expect(await again).toMatchObject({ hasKey: false, pendingAddress: "https://modeles.exemple.fr" });
  });

  it("sans modèle choisi, la clé confirmée apporte le DeepSeek le plus récent ; un modèle déjà choisi reste (#1670)", async () => {
    const unset = { service: { ...config().service, model: "" } };
    const backend = createDemoBackend();
    const events = await listen(backend);
    expect((await confirmed(backend, unset)).config?.service.model).toBe("deepseek-v4-pro");
    // La clé et le modèle arrivent dans le même état : jamais l'une sans l'autre.
    expect(events.filter((state) => state.hasKey).map((state) => state.config?.service.model)).toEqual(["deepseek-v4-pro"]);
    // La clé de l'adresse là, un modèle rangé ne s'efface pas, même quand une autre clé attend ; elle ne le remplace pas.
    await expect(reply(backend.digestConfigure(config(unset)))).rejects.toThrow("Modèle refusé\u00a0: il est vide.");
    await reply(backend.digestConfigure(config()));
    const asked = backend.digestRequestKey();
    await vi.advanceTimersByTimeAsync(100);
    expect((await asked).pendingAddress).toBe("https://modeles.exemple.fr");
    const refused = expect(backend.digestConfigure(config(unset))).rejects.toThrow("Modèle refusé\u00a0: il est vide.");
    await vi.advanceTimersByTimeAsync(300);
    await refused;
    expect((await backend.digestState()).pendingAddress).toBe("https://modeles.exemple.fr");
    expect((await backend.digestState()).config?.service.model).toBe("modele-rapide");
    // Le conseil : rien pour une autre famille ni pour le plus récent, le plus récent pour un ancien ou sans choix.
    const url = "https://modeles.exemple.fr";
    for (const [current, suggested] of [
      ["modele-rapide", null],
      ["deepseek-v4-pro", null],
      ["deepseek-v3.2", "deepseek-v4-pro"],
      ["", "deepseek-v4-pro"],
    ]) {
      expect((await reply(backend.digestModels(url, current ?? ""))).suggested, String(current)).toBe(suggested);
    }
  });

  it("« Saisir la clé » : refusé sans réglages ; ensuite l'adresse rangée attend, puis la clé est confirmée", async () => {
    const backend = createDemoBackend();
    const events = await listen(backend);
    await expect(reply(backend.digestRequestKey())).rejects.toThrow("La synthèse n'est pas activée\u00a0: aucune clé n'est à saisir.");
    await confirmed(backend);
    const asked = backend.digestRequestKey();
    await vi.advanceTimersByTimeAsync(100);
    expect(await asked).toMatchObject({ pendingAddress: "https://modeles.exemple.fr" });
    await vi.advanceTimersByTimeAsync(1_000);
    expect(events[events.length - 1]).toMatchObject({ hasKey: true, pendingAddress: null });
  });

  it("sans clé confirmée pour l'adresse, ni « Vérifier » ni « Essayer » : la phrase exacte du moteur", async () => {
    const backend = createDemoBackend();
    await reply(backend.iterionInstall());
    await expect(reply(backend.digestModels("https://modeles.exemple.fr", ""))).rejects.toThrow(NO_CONFIRMED_KEY);
    await expect(reply(backend.digestPreview(config()))).rejects.toThrow(NO_CONFIRMED_KEY);
    await confirmed(backend);
    // La clé d'une adresse ne sert pas une autre.
    await expect(reply(backend.digestModels("https://autre.exemple.fr", ""))).rejects.toThrow(NO_CONFIRMED_KEY);
    const moved = config({ service: { baseUrl: "https://autre.exemple.fr", model: "m", effort: null } });
    await expect(reply(backend.digestPreview(moved))).rejects.toThrow(NO_CONFIRMED_KEY);
  });

  it("les canaux tels que le moteur les juge : message direct et conversation à plusieurs exclus, externe exclu, invitation absente", async () => {
    const backend = createDemoBackend();
    const state = await backend.digestState();
    const exclusion = (id: string) => state.joinedRooms.find((room) => room.roomId === id)?.exclusion;
    expect(exclusion("atlas-dev")).toBeNull();
    expect(exclusion("dm-ml")).toBe("direct");
    expect(exclusion("dm-grp")).toBe("direct");
    expect(exclusion("presta")).toBe("external");
    const invited = (await backend.roomsSnapshot()).channels.filter((c) => c.invited).map((c) => c.id);
    for (const id of invited) expect(state.joinedRooms.some((room) => room.roomId === id), id).toBe(false);
    // Triés par identifiant, comme le moteur.
    const ids = state.joinedRooms.map((room) => room.roomId);
    expect(ids).toEqual([...ids].sort());
    expect(state).toMatchObject({ pendingRooms: [], excludedRooms: [] });
  });

  it("« Tous » au passage, sans canal montré, retient les canaux admis à l'instant ; déjà « Tous », le scope rangé est gardé quoi que la page envoie", async () => {
    const backend = createDemoBackend();
    const before = await backend.digestState();
    const admitted = before.joinedRooms.filter((room) => room.exclusion === null).map((room) => room.roomId);
    const first = await confirmed(backend, { scope: { kind: "all", rooms: [] } });
    expect(first.config?.scope).toEqual({ kind: "all", rooms: admitted, dismissed: [] });
    expect(first.pendingRooms).toEqual([]);
    // La page renvoie autre chose : les listes du moteur restent.
    const again = await reply(backend.digestConfigure(config({ scope: { kind: "all", rooms: ["atlas-dev"], dismissed: [] } })));
    expect(again.config?.scope).toEqual(first.config?.scope);
    // Écarter retire un canal lu ; ajouter le remet.
    const dismissed = await reply(backend.digestRoomDismiss("atlas-dev"));
    expect(dismissed.config?.scope).toMatchObject({ dismissed: ["atlas-dev"] });
    expect(dismissed.config?.scope.rooms).not.toContain("atlas-dev");
    const included = await reply(backend.digestRoomInclude("atlas-dev"));
    expect(included.config?.scope).toEqual(first.config?.scope);
    // Un message direct ne s'ajoute pas ; en « choisis », ni ajouter ni écarter.
    await expect(reply(backend.digestRoomInclude("dm-ml"))).rejects.toThrow("Canal «\u00a0dm-ml\u00a0» refusé\u00a0: c'est un message direct, que la synthèse ne lit jamais.");
    await reply(backend.digestConfigure(config()));
    await expect(reply(backend.digestRoomInclude("atlas-dev"))).rejects.toThrow(/ne lit pas «\u00a0Tous les canaux\u00a0»/);
    await expect(reply(backend.digestRoomDismiss("atlas-dev"))).rejects.toThrow(/ne lit pas «\u00a0Tous les canaux\u00a0»/);
  });

  it("« Changer la clé… » puis « Enregistrer » à la même adresse : l'attente de la fenêtre reste, comme dans le moteur", async () => {
    const backend = createDemoBackend();
    await confirmed(backend, { scope: { kind: "selected", rooms: ["atlas-dev"] } });
    expect(await backend.digestState()).toMatchObject({ hasKey: true, pendingAddress: null });
    const url = (await backend.digestState()).config?.service.baseUrl;
    // « Changer la clé… » : la fenêtre s'ouvre pour l'adresse confirmée.
    const asked = backend.digestRequestKey();
    await vi.advanceTimersByTimeAsync(150);
    expect(await asked).toMatchObject({ pendingAddress: url });
    // Avant sa décision, un « Enregistrer » d'autre chose, à la même adresse.
    const saved = backend.digestConfigure(config({ scope: { kind: "selected", rooms: ["atlas-dev", "dev-front"] } }));
    await vi.advanceTimersByTimeAsync(300);
    expect((await saved).pendingAddress).toBe(url);
  });

  it("« Tous » au passage, des canaux à écarter : refusé comme le moteur", async () => {
    const backend = createDemoBackend();
    await expect(reply(backend.digestConfigure(config({ scope: { kind: "all", rooms: [], dismissed: ["atlas-dev"] } })))).rejects.toThrow(
      /un canal ne s'écarte qu'une fois/,
    );
  });

  it("un canal rejoint en « Tous » attend d'être ajouté (`pendingRooms`), puis s'ajoute", async () => {
    const backend = createDemoBackend();
    const events = await listen(backend);
    const first = await confirmed(backend, { scope: { kind: "all", rooms: [] } });
    expect(first.config?.scope.rooms).not.toContain("data");
    await reply(backend.join("data", []));
    expect(events[events.length - 1]?.pendingRooms).toEqual(["data"]);
    const included = await reply(backend.digestRoomInclude("data"));
    expect(included.config?.scope.rooms).toContain("data");
    expect(included.pendingRooms).toEqual([]);
  });

  // Les règles du moteur, fonction par fonction (`src-tauri/src/matrix/digest.rs`) : la démo
  // refuse ce qu'il refuse et accepte ce qu'il accepte. `ok` : le moteur l'accepte.
  const at = (baseUrl: string) => ({ service: { baseUrl, model: "m", effort: null } });
  const service = (over: Partial<DigestConfig["service"]>) => ({ service: { baseUrl: "https://modeles.exemple.fr", model: "m", effort: null, ...over } });
  const answers = (over: Partial<DigestConfig["answers"]>) => ({ answers: { ...config().answers, ...over } });
  const rooms = (list: string[]) => ({ scope: { kind: "selected" as const, rooms: list } });
  const daily = (hour: string) => ({ schedule: { kind: "daily" as const, at: hour } });
  const RULES: [rule: string, what: string, over: Partial<DigestConfigSent>, refusal: RegExp | "ok"][] = [
    // checked_url
    ["checked_url", "sans schéma", at("modeles.exemple.fr"), /illisible/],
    ["checked_url", "en http", at("http://modeles.exemple.fr"), /doit commencer par https/],
    ["checked_url", "avec un identifiant", at("https://agent@modeles.exemple.fr"), /ni identifiant/],
    ["checked_url", "avec un mot de passe", at("https://agent:secret@modeles.exemple.fr"), /ni identifiant/],
    ["checked_url", "avec une requête", at("https://modeles.exemple.fr?x=1"), /ni requête/],
    ["checked_url", "avec une requête vide", at("https://modeles.exemple.fr/v1/?"), /ni requête/],
    ["checked_url", "avec un fragment", at("https://modeles.exemple.fr#x"), /ni fragment/],
    ["checked_url", "avec un fragment vide", at("https://modeles.exemple.fr/v1#"), /ni fragment/],
    ["checked_url", "de 256 caractères", at(`https://modeles.exemple.fr/${"a".repeat(229)}`), "ok"],
    ["checked_url", "de 257 caractères", at(`https://modeles.exemple.fr/${"a".repeat(230)}`), /256 caractères/],
    ["checked_url", "trop longue une fois encodée", at(`https://modeles.exemple.fr/${"é".repeat(40)}`), /256 caractères/],
    // check_model
    // Vide, le moteur le choisit à la confirmation de la clé (#1670).
    ["check_model", "vide", service({ model: "" }), "ok"],
    ["check_model", "de 200 caractères", service({ model: "m".repeat(200) }), "ok"],
    ["check_model", "de 201 caractères", service({ model: "m".repeat(201) }), /200 caractères/],
    ["check_model", "avec une espace", service({ model: "modele essai" }), /espace ou un caractère invisible/],
    ["check_model", "avec un contrôle du sens d'écriture", service({ model: "m\u202eodele" }), /espace ou un caractère invisible/],
    // checked : effort
    ["checked", "effort absent", service({ effort: null }), "ok"],
    ...["low", "medium", "high", "xhigh", "max"].map(
      (effort): (typeof RULES)[number] => ["checked", `effort ${effort}`, service({ effort }), "ok"],
    ),
    ["checked", "effort inconnu", service({ effort: "extreme" }), /effort/],
    // checked : consigne
    ["checked", "consigne blanche", { brief: " \n\t" }, /consigne est vide/],
    ["checked", "consigne invisible", { brief: "\u200b\u2060" }, /consigne est vide/],
    ["checked", "consigne de 8000 caractères", { brief: "😀".repeat(8000) }, "ok"],
    ["checked", "consigne de 8001 caractères", { brief: "x".repeat(8001) }, /8000 caractères/],
    // check_rooms
    ["check_rooms", "aucun canal", rooms([]), /aucun canal/],
    ["check_rooms", "un canal que le compte n'a pas rejoint", rooms(["atlas-dev", "jamais-rejoint"]), /«\u00a0jamais-rejoint\u00a0» refusé\u00a0: ce compte ne l'a pas rejoint\./],
    ["check_admitted", "un message direct", rooms(["atlas-dev", "dm-ml"]), /«\u00a0dm-ml\u00a0» refusé\u00a0: c'est un message direct, que la synthèse ne lit jamais\./],
    ["check_admitted", "un salon ouvert aux externes", rooms(["presta"]), /«\u00a0presta\u00a0» refusé\u00a0: il est ouvert aux externes/],
    ["check_rooms", "un canal deux fois", rooms(["atlas-dev", "dev-front", "atlas-dev"]), /atlas-dev est choisi deux fois/],
    ["all_scope", "tous les canaux, au passage, sans canal montré", { scope: { kind: "all", rooms: [] } }, "ok"],
    ["all_scope", "tous les canaux, au passage, ceux montrés", { scope: { kind: "all", rooms: ["atlas-dev", "dev-front"] } }, "ok"],
    ["all_scope", "tous, un message direct montré", { scope: { kind: "all", rooms: ["dm-ml"], dismissed: [] } }, /c'est un message direct/],
    // check_schedule
    ["check_schedule", "à la demande", { schedule: { kind: "manual" } }, "ok"],
    ["check_schedule", "toutes les 2 heures", { schedule: { kind: "every", hours: 2 } }, "ok"],
    ["check_schedule", "toutes les 4 heures", { schedule: { kind: "every", hours: 4 } }, "ok"],
    ["check_schedule", "toutes les 3 heures", { schedule: { kind: "every", hours: 3 } }, /2 ou de 4 heures/],
    ["check_schedule", "à 00:00", daily("00:00"), "ok"],
    ["check_schedule", "à 23:59", daily("23:59"), "ok"],
    ["check_schedule", "à 24:00", daily("24:00"), /heure/],
    ["check_schedule", "à 12:60", daily("12:60"), /heure/],
    ["check_schedule", "à 7:30", daily("7:30"), /heure/],
    ["check_schedule", "heure vide", daily(""), /heure/],
    // check_answers
    ["check_answers", "longueur detailed", answers({ length: "detailed" }), "ok"],
    ["check_answers", "longueur inconnue", answers({ length: "long" }), /longueur/],
    ["check_answers", "regroupement channel", answers({ grouping: "channel" }), "ok"],
    ["check_answers", "regroupement inconnu", answers({ grouping: "date" }), /regroupement/],
    ["check_answers", "rôle de 2000 caractères", answers({ role: "é".repeat(2000) }), "ok"],
    ["check_answers", "rôle de 2001 caractères", answers({ role: "r".repeat(2001) }), /2000 caractères/],
    ["check_answers", "« autre chose qui compte » de 2001 caractères", answers({ mattersMore: "r".repeat(2001) }), /2000 caractères/],
    ["check_answers", "« autre chose qui ne compte pas » de 2001 caractères", answers({ ignoreMore: "r".repeat(2001) }), /2000 caractères/],
    ["check_answers", "20 sujets", answers({ matters: Array.from({ length: 20 }, (_, i) => `s${i}`) }), "ok"],
    ["check_answers", "21 sujets qui comptent", answers({ matters: Array.from({ length: 21 }, (_, i) => `s${i}`) }), /20 éléments/],
    ["check_answers", "21 sujets qui ne comptent pas", answers({ ignore: Array.from({ length: 21 }, (_, i) => `s${i}`) }), /20 éléments/],
    ["check_answers", "un sujet de 201 caractères", answers({ ignore: ["s".repeat(201)] }), /200 caractères/],
  ];

  for (const [rule, what, over, refusal] of RULES) {
    it(`${rule} : ${what} — ${refusal === "ok" ? "accepté" : "refusé"}`, async () => {
      const backend = createDemoBackend();
      const asked = reply(backend.digestConfigure(config(over)));
      if (refusal === "ok") {
        expect((await asked).enabled).toBe(true);
      } else {
        await expect(asked).rejects.toThrow(refusal);
        expect((await backend.digestState()).enabled).toBe(false);
      }
    });
  }

  it("l'adresse est rangée comme le moteur la range, et la clé confirmée la sert sous toutes ses écritures", async () => {
    const backend = createDemoBackend();
    const state = await confirmed(backend, at("HTTPS://Modeles.Exemple.FR:443/v1/"));
    expect(state.config?.service.baseUrl).toBe("https://modeles.exemple.fr/v1");
    expect(state.hasKey).toBe(true);
    for (const same of ["https://modeles.exemple.fr/v1", "https://modeles.exemple.fr/v1/", "HTTPS://Modeles.Exemple.FR/v1"]) {
      const kept = await reply(backend.digestConfigure(config(at(same))));
      expect(kept, same).toMatchObject({ hasKey: true, pendingAddress: null, config: { service: { baseUrl: "https://modeles.exemple.fr/v1" } } });
      expect(await reply(backend.digestModels(same, "")), same).toHaveProperty("models.length", 6);
    }
    const other = await reply(backend.digestConfigure(config(at("https://modeles.exemple.fr/V1"))));
    expect(other).toMatchObject({ hasKey: false, pendingAddress: "https://modeles.exemple.fr/V1" });
    await expect(reply(backend.digestModels("https://modeles.exemple.fr/v1/?", ""))).rejects.toThrow(/ni requête/);
  });

  it("un canal quitté sort des réglages, et des canaux lisibles", async () => {
    const backend = createDemoBackend();
    const events = await listen(backend);
    await confirmed(backend);
    await reply(backend.leave("dev-front"));
    const after = events[events.length - 1];
    expect(after?.config?.scope).toEqual({ kind: "selected", rooms: ["atlas-dev"] });
    expect(after?.joinedRooms.some((room) => room.roomId === "dev-front")).toBe(false);
    await expect(reply(backend.digestConfigure(config()))).rejects.toThrow(/«\u00a0dev-front\u00a0» refusé\u00a0: ce compte ne l'a pas rejoint/);
  });

  it("la synthèse d'essai vient de vrais messages des canaux choisis, sans être gardée", async () => {
    const backend = createDemoBackend();
    await reply(backend.iterionInstall());
    await confirmed(backend);
    const rooms = new Set((await backend.roomsSnapshot()).channels.map((c) => c.id));
    const entry = await reply(backend.digestPreview(config()));
    expect(entry?.items.length).toBe(2);
    for (const item of entry?.items ?? []) {
      for (const source of item.sources) {
        expect(rooms.has(source.roomId)).toBe(true);
        expect(["atlas-dev", "dev-front"]).toContain(source.roomId);
      }
    }
    // Un seul des deux canaux : seul son point reste. Aucun : rien à signaler.
    const one = await reply(backend.digestPreview(config({ scope: { kind: "selected", rooms: ["atlas-dev"] } })));
    expect(one?.items.map((i) => i.sources.map((s) => s.roomId))).toEqual([["atlas-dev"]]);
    expect(one).toMatchObject({ rooms: 1, messages: 1 });
    expect(await reply(backend.digestPreview(config({ scope: { kind: "selected", rooms: ["general"] } })))).toBeNull();
    expect((await backend.digestState()).entries).toEqual([]);
    // « Tous » : l'aperçu lit les canaux retenus par le moteur.
    expect((await reply(backend.digestPreview(config({ scope: { kind: "all", rooms: [] } }))))?.items).toHaveLength(2);
  });

  // Trois comportements du moteur que la démo tient comme lui.

  it("« Actualiser » sans Synthèse activée : la place est annoncée prise puis rendue, et le refus est celui du moteur", async () => {
    const backend = createDemoBackend();
    const running: boolean[] = [];
    await backend.on(
      new Proxy({} as BackendEvents, {
        get: (_, name) => (name === "digest" ? (state: DigestState) => running.push(state.running) : () => {}),
      }),
    );
    await expect(reply(backend.digestRunNow())).rejects.toThrow("La synthèse n'est pas activée.");
    expect(running).toEqual([true, false]);
    expect((await backend.digestState()).running).toBe(false);
  });

  it("de nouveaux réglages arrêtent l'aperçu en cours ; refusés, ils le laissent finir", async () => {
    const backend = createDemoBackend();
    await reply(backend.iterionInstall());
    await confirmed(backend);
    const stopped = backend.digestPreview(config()).then(
      () => "fini",
      (e: Error) => e.message,
    );
    await vi.advanceTimersByTimeAsync(100);
    await reply(backend.digestConfigure(config()));
    expect(await stopped).toBe("La synthèse a été arrêtée.");

    const kept = backend.digestPreview(config()).then(
      (entry) => (entry ? "fini" : "rien"),
      (e: Error) => e.message,
    );
    await vi.advanceTimersByTimeAsync(100);
    await expect(reply(backend.digestConfigure(config({ brief: " " })))).rejects.toThrow(/consigne est vide/);
    expect(await reply(kept)).toBe("fini");
  });

  it("« Actualiser » arrêté par de nouveaux réglages : rien n'est noté, la commande rend la phrase du moteur", async () => {
    const backend = createDemoBackend();
    const before = await confirmed(backend);
    const run = backend.digestRunNow().then(
      () => "fini",
      (e: Error) => e.message,
    );
    await vi.advanceTimersByTimeAsync(100);
    await reply(backend.digestConfigure(config({ brief: "Autre." })));
    expect(await run).toBe("La synthèse a été arrêtée.");
    const after = await backend.digestState();
    expect(after).toMatchObject({ running: false, lastRun: before.lastRun });
  });

});

describe("démo ?synthese-assistant&refus-synthese-cle (#1023)", () => {
  beforeEach(() => vi.useFakeTimers({ toFake: ["setTimeout"] }));
  afterEach(() => vi.useRealTimers());

  it("la première fenêtre de confirmation est refusée : l'attente oubliée, sans clé ; la suivante confirme", async () => {
    window.history.replaceState(null, "", "/?synthese-assistant&refus-synthese-cle");
    vi.resetModules();
    const demo = await import("./demo");
    const backend = demo.createDemoBackend();
    const events = await listen(backend);
    await reply(backend.digestConfigure(config()));
    expect(events[events.length - 1]).toMatchObject({ enabled: true, hasKey: false, pendingAddress: null });
    // Sans clé confirmée, « Actualiser » note l'échec avec la phrase du moteur.
    const failed = await reply(backend.digestRunNow());
    expect(failed.lastRun).toMatchObject({ error: NO_CONFIRMED_KEY, found: false });
    await reply(backend.digestRequestKey());
    expect(events[events.length - 1]).toMatchObject({ hasKey: true, pendingAddress: null });
    window.history.replaceState(null, "", "/?synthese-assistant");
  });
});
