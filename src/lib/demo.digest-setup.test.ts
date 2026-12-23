// @vitest-environment jsdom
// La démo `?synthese-assistant` (#1023) tient le contrat du moteur : rien d'activé au départ, la
// clé exigée pour toute adresse nouvelle, les refus dits par une phrase, la synthèse d'essai
// bornée aux canaux choisis, et le téléchargement qui annonce son avancée.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { BackendEvents, DigestConfig, DigestState, EngineProgress } from "./types";

vi.hoisted(() => {
  window.history.replaceState(null, "", "/?synthese-assistant");
});

const { createDemoBackend } = await import("./demo");

const config = (over: Partial<DigestConfig> = {}): DigestConfig => ({
  service: { baseUrl: "https://modeles.exemple.fr", model: "modele-rapide", effort: null },
  scope: { kind: "selected", rooms: ["atlas-dev", "dev-front"] },
  brief: "Consigne.",
  answers: { role: "", matters: [], mattersMore: "", ignore: [], ignoreMore: "", length: "short", grouping: "priority" },
  schedule: { kind: "manual" },
  banner: false,
  ...over,
});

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
    await expect(backend.digestPreview(config(), "cle")).rejects.toThrow("le moteur de synthèse n’est pas téléchargé.");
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

  it("activer range les réglages, sans la clé, et l'annonce ; l'adresse changée, la clé est exigée", async () => {
    const backend = createDemoBackend();
    const events: DigestState[] = [];
    await backend.on(
      new Proxy({} as BackendEvents, {
        get: (_, name) => (name === "digest" ? (state: DigestState) => events.push(state) : () => {}),
      }),
    );
    await expect(reply(backend.digestConfigure(config(), null))).rejects.toThrow("la clé du service est demandée pour cette adresse.");
    expect((await backend.digestState()).enabled).toBe(false);

    const state = await reply(backend.digestConfigure(config(), "CLE-1023"));
    expect(state).toMatchObject({ enabled: true, hasKey: true, config: config() });
    expect(events).toEqual([state]);
    expect(JSON.stringify(state)).not.toContain("CLE-1023");

    // La même adresse : la clé rangée suffit. Un chemin de plus : il la faut de nouveau.
    await reply(backend.digestConfigure(config({ brief: "Autre." }), null));
    const moved = config({ service: { baseUrl: "https://modeles.exemple.fr/v2", model: "modele-rapide", effort: null } });
    await expect(reply(backend.digestConfigure(moved, null))).rejects.toThrow("la clé du service est demandée pour cette adresse.");
    await expect(reply(backend.digestModels("https://modeles.exemple.fr/v2", null))).rejects.toThrow(/clé du service/);
    expect(await reply(backend.digestModels("https://modeles.exemple.fr", null))).toEqual([
      "modele-de-demonstration",
      "modele-rapide",
      "modele-approfondi",
    ]);

    // Désactiver efface tout, la clé comprise.
    const off = await reply(backend.digestDisable());
    expect(off).toMatchObject({ available: true, enabled: false, hasKey: false, config: null, entries: [] });
    await expect(reply(backend.digestConfigure(config(), null))).rejects.toThrow(/clé du service/);
  });

  // Les règles du moteur, fonction par fonction (`src-tauri/src/matrix/digest.rs`) : la démo
  // refuse ce qu'il refuse et accepte ce qu'il accepte. `ok` : le moteur l'accepte.
  const at = (baseUrl: string) => ({ service: { baseUrl, model: "m", effort: null } });
  const service = (over: Partial<DigestConfig["service"]>) => ({ service: { baseUrl: "https://modeles.exemple.fr", model: "m", effort: null, ...over } });
  const answers = (over: Partial<DigestConfig["answers"]>) => ({ answers: { ...config().answers, ...over } });
  const rooms = (list: string[]) => ({ scope: { kind: "selected" as const, rooms: list } });
  const daily = (hour: string) => ({ schedule: { kind: "daily" as const, at: hour } });
  const RULES: [rule: string, what: string, over: Partial<DigestConfig>, key: string | null, refusal: RegExp | "ok"][] = [
    // checked_url
    ["checked_url", "sans schéma", at("modeles.exemple.fr"), "cle", /illisible/],
    ["checked_url", "en http", at("http://modeles.exemple.fr"), "cle", /doit commencer par https/],
    ["checked_url", "avec un identifiant", at("https://agent@modeles.exemple.fr"), "cle", /ni identifiant/],
    ["checked_url", "avec un mot de passe", at("https://agent:secret@modeles.exemple.fr"), "cle", /ni identifiant/],
    ["checked_url", "avec une requête", at("https://modeles.exemple.fr?x=1"), "cle", /ni requête/],
    ["checked_url", "avec une requête vide", at("https://modeles.exemple.fr/v1/?"), "cle", /ni requête/],
    ["checked_url", "avec un fragment", at("https://modeles.exemple.fr#x"), "cle", /ni fragment/],
    ["checked_url", "avec un fragment vide", at("https://modeles.exemple.fr/v1#"), "cle", /ni fragment/],
    ["checked_url", "de 2048 caractères", at(`https://modeles.exemple.fr/${"a".repeat(2021)}`), "cle", "ok"],
    ["checked_url", "de 2049 caractères", at(`https://modeles.exemple.fr/${"a".repeat(2022)}`), "cle", /2048 caractères/],
    ["checked_url", "trop longue une fois encodée", at(`https://modeles.exemple.fr/${"é".repeat(400)}`), "cle", /2048 caractères/],
    // check_model
    ["check_model", "vide", service({ model: "" }), "cle", /modèle/],
    ["check_model", "de 200 caractères", service({ model: "m".repeat(200) }), "cle", "ok"],
    ["check_model", "de 201 caractères", service({ model: "m".repeat(201) }), "cle", /200 caractères/],
    ["check_model", "avec une espace", service({ model: "modele essai" }), "cle", /espace ou un caractère invisible/],
    ["check_model", "avec un contrôle du sens d'écriture", service({ model: "m\u202eodele" }), "cle", /espace ou un caractère invisible/],
    // checked : effort
    ["checked", "effort absent", service({ effort: null }), "cle", "ok"],
    ...["low", "medium", "high", "xhigh", "max"].map(
      (effort): (typeof RULES)[number] => ["checked", `effort ${effort}`, service({ effort }), "cle", "ok"],
    ),
    ["checked", "effort inconnu", service({ effort: "extreme" }), "cle", /effort/],
    // checked : consigne
    ["checked", "consigne blanche", { brief: " \n\t" }, "cle", /consigne est vide/],
    ["checked", "consigne invisible", { brief: "\u200b\u2060" }, "cle", /consigne est vide/],
    ["checked", "consigne de 8000 caractères", { brief: "😀".repeat(8000) }, "cle", "ok"],
    ["checked", "consigne de 8001 caractères", { brief: "x".repeat(8001) }, "cle", /8000 caractères/],
    // check_rooms
    ["check_rooms", "aucun canal", rooms([]), "cle", /aucun canal/],
    ["check_rooms", "un canal que le compte n'a pas rejoint", rooms(["atlas-dev", "jamais-rejoint"]), "cle", /jamais-rejoint n’est pas rejoint/],
    ["check_rooms", "un canal deux fois", rooms(["atlas-dev", "dev-front", "atlas-dev"]), "cle", /atlas-dev est choisi deux fois/],
    ["check_rooms", "tous les canaux : pas de liste à relire", { scope: { kind: "all", includeDirect: true } }, "cle", "ok"],
    // check_schedule
    ["check_schedule", "à la demande", { schedule: { kind: "manual" } }, "cle", "ok"],
    ["check_schedule", "toutes les 2 heures", { schedule: { kind: "every", hours: 2 } }, "cle", "ok"],
    ["check_schedule", "toutes les 4 heures", { schedule: { kind: "every", hours: 4 } }, "cle", "ok"],
    ["check_schedule", "toutes les 3 heures", { schedule: { kind: "every", hours: 3 } }, "cle", /2 ou de 4 heures/],
    ["check_schedule", "à 00:00", daily("00:00"), "cle", "ok"],
    ["check_schedule", "à 23:59", daily("23:59"), "cle", "ok"],
    ["check_schedule", "à 24:00", daily("24:00"), "cle", /heure/],
    ["check_schedule", "à 12:60", daily("12:60"), "cle", /heure/],
    ["check_schedule", "à 7:30", daily("7:30"), "cle", /heure/],
    ["check_schedule", "heure vide", daily(""), "cle", /heure/],
    // check_answers
    ["check_answers", "longueur detailed", answers({ length: "detailed" }), "cle", "ok"],
    ["check_answers", "longueur inconnue", answers({ length: "long" }), "cle", /longueur/],
    ["check_answers", "regroupement channel", answers({ grouping: "channel" }), "cle", "ok"],
    ["check_answers", "regroupement inconnu", answers({ grouping: "date" }), "cle", /regroupement/],
    ["check_answers", "rôle de 2000 caractères", answers({ role: "é".repeat(2000) }), "cle", "ok"],
    ["check_answers", "rôle de 2001 caractères", answers({ role: "r".repeat(2001) }), "cle", /2000 caractères/],
    ["check_answers", "« autre chose qui compte » de 2001 caractères", answers({ mattersMore: "r".repeat(2001) }), "cle", /2000 caractères/],
    ["check_answers", "« autre chose qui ne compte pas » de 2001 caractères", answers({ ignoreMore: "r".repeat(2001) }), "cle", /2000 caractères/],
    ["check_answers", "20 sujets", answers({ matters: Array.from({ length: 20 }, (_, i) => `s${i}`) }), "cle", "ok"],
    ["check_answers", "21 sujets qui comptent", answers({ matters: Array.from({ length: 21 }, (_, i) => `s${i}`) }), "cle", /20 éléments/],
    ["check_answers", "21 sujets qui ne comptent pas", answers({ ignore: Array.from({ length: 21 }, (_, i) => `s${i}`) }), "cle", /20 éléments/],
    ["check_answers", "un sujet de 201 caractères", answers({ ignore: ["s".repeat(201)] }), "cle", /200 caractères/],
    // checked_key
    ["checked_key", "blanche", {}, "   ", /clé du service est vide/],
    ["checked_key", "entourée de blancs", {}, "  cle  ", "ok"],
    ["checked_key", "de 512 caractères", {}, "k".repeat(512), "ok"],
    ["checked_key", "de 513 caractères", {}, "k".repeat(513), /512 caractères/],
    ["checked_key", "avec une espace", {}, "cle secrete", /espace ou un caractère invisible/],
    ["checked_key", "avec un caractère de contrôle", {}, "cle\u0007", /espace ou un caractère invisible/],
    // digest_configure : la clé rangée
    ["digest_configure", "sans clé donnée ni rangée", {}, null, /clé du service est demandée/],
  ];

  for (const [rule, what, over, key, refusal] of RULES) {
    it(`${rule} : ${what} — ${refusal === "ok" ? "accepté" : "refusé"}`, async () => {
      const backend = createDemoBackend();
      const asked = reply(backend.digestConfigure(config(over), key));
      if (refusal === "ok") {
        expect((await asked).enabled).toBe(true);
      } else {
        await expect(asked).rejects.toThrow(refusal);
        expect((await backend.digestState()).enabled).toBe(false);
      }
    });
  }

  it("l'adresse est rangée comme le moteur la range, et la clé rangée la sert sous toutes ses écritures", async () => {
    const backend = createDemoBackend();
    const state = await reply(backend.digestConfigure(config(at("HTTPS://Modeles.Exemple.FR:443/v1/")), "cle"));
    expect(state.config?.service.baseUrl).toBe("https://modeles.exemple.fr/v1");
    for (const same of ["https://modeles.exemple.fr/v1", "https://modeles.exemple.fr/v1/", "HTTPS://Modeles.Exemple.FR/v1"]) {
      expect((await reply(backend.digestConfigure(config(at(same)), null))).config?.service.baseUrl, same).toBe("https://modeles.exemple.fr/v1");
      expect(await reply(backend.digestModels(same, null)), same).toHaveLength(3);
    }
    await expect(reply(backend.digestConfigure(config(at("https://modeles.exemple.fr/V1")), null))).rejects.toThrow(/clé du service/);
    await expect(reply(backend.digestModels("https://modeles.exemple.fr/v1/?", "cle"))).rejects.toThrow(/ni requête/);
    await expect(reply(backend.digestModels("https://modeles.exemple.fr/v1", "cle secrete"))).rejects.toThrow(/espace ou un caractère invisible/);
  });

  it("un canal quitté après l'activation est refusé à l'enregistrement suivant", async () => {
    const backend = createDemoBackend();
    await backend.on(new Proxy({} as BackendEvents, { get: () => () => {} }));
    await reply(backend.digestConfigure(config(), "cle"));
    await reply(backend.leave("dev-front"));
    await expect(reply(backend.digestConfigure(config(), null))).rejects.toThrow(/dev-front n’est pas rejoint/);
    await expect(reply(backend.digestPreview(config(), null))).rejects.toThrow(/dev-front n’est pas rejoint|moteur de synthèse/);
  });

  it("la synthèse d'essai vient de vrais messages des canaux choisis, sans être gardée", async () => {
    const backend = createDemoBackend();
    await reply(backend.iterionInstall());
    const rooms = new Set((await backend.roomsSnapshot()).channels.map((c) => c.id));
    const entry = await reply(backend.digestPreview(config(), "cle"));
    expect(entry?.items.length).toBe(2);
    for (const item of entry?.items ?? []) {
      for (const source of item.sources) {
        expect(rooms.has(source.roomId)).toBe(true);
        expect(["atlas-dev", "dev-front"]).toContain(source.roomId);
      }
    }
    // Un seul des deux canaux : seul son point reste. Aucun : rien à signaler.
    const one = await reply(backend.digestPreview(config({ scope: { kind: "selected", rooms: ["atlas-dev"] } }), "cle"));
    expect(one?.items.map((i) => i.sources.map((s) => s.roomId))).toEqual([["atlas-dev"]]);
    expect(one).toMatchObject({ rooms: 1, messages: 1 });
    expect(await reply(backend.digestPreview(config({ scope: { kind: "selected", rooms: ["general"] } }), "cle"))).toBeNull();
    expect((await backend.digestState()).entries).toEqual([]);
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
    const stopped = backend.digestPreview(config(), "cle").then(
      () => "fini",
      (e: Error) => e.message,
    );
    await vi.advanceTimersByTimeAsync(100);
    await reply(backend.digestConfigure(config(), "cle"));
    expect(await stopped).toBe("La synthèse a été arrêtée.");

    const kept = backend.digestPreview(config(), null).then(
      (entry) => (entry ? "fini" : "rien"),
      (e: Error) => e.message,
    );
    await vi.advanceTimersByTimeAsync(100);
    await expect(reply(backend.digestConfigure(config({ brief: " " }), null))).rejects.toThrow(/consigne est vide/);
    expect(await reply(kept)).toBe("fini");
  });
});
