// Synthèse (#1022) : non-lus, points par importance, libellés et ligne d’état.

import { describe, expect, it } from "vitest";
import {
  checkedDigest,
  clip,
  coverage,
  DIGEST_STOPPED,
  digestStatus,
  KEY_WAITING_STATUS,
  digestTitle,
  EXCERPT_MAX,
  exclusionText,
  groupItems,
  latestDigest,
  lacksModel,
  NO_CONFIRMED_KEY,
  NO_KEY_STATUS,
  NO_MODEL,
  NO_MODEL_STATUS,
  NO_DIGEST,
  period,
  unreadDigests,
} from "./digest";
import { quotePreview } from "./format";
import type { DigestEntry, DigestItem, DigestState } from "./types";

const at = (day: number, hour: number, minute = 0) => new Date(2026, 11, day, hour, minute).getTime();

const entry = (id: string, ts: number, over: Partial<DigestEntry> = {}): DigestEntry => ({
  id,
  ts,
  title: `Synthèse ${id}`,
  items: [],
  from: ts - 3_600_000,
  to: ts,
  rooms: 6,
  messages: 42,
  truncated: false,
  ...over,
});

const item = (title: string, importance: DigestItem["importance"]): DigestItem => ({ title, summary: "", importance, sources: [] });

const state = (over: Partial<DigestState> = {}): DigestState => ({ ...NO_DIGEST, available: true, enabled: true, hasKey: true, ...over });

describe("synthèses non lues", () => {
  it("une synthèse est non lue quand elle est plus récente que le repère", () => {
    const entries = [entry("a", 100), entry("b", 200), entry("c", 300)];
    expect(unreadDigests(state({ entries, seen: 0 }))).toBe(3);
    expect(unreadDigests(state({ entries, seen: 100 }))).toBe(2);
    expect(unreadDigests(state({ entries, seen: 200 }))).toBe(1);
    // Le repère sur la plus récente : tout est lu.
    expect(unreadDigests(state({ entries, seen: 300 }))).toBe(0);
    expect(unreadDigests(state({ entries: [], seen: 0 }))).toBe(0);
  });

  it("la plus récente est celle de la date la plus grande, quel que soit l’ordre reçu", () => {
    expect(latestDigest(state({ entries: [entry("a", 100), entry("c", 300), entry("b", 200)] }))).toBe(300);
    expect(latestDigest(state({ entries: [entry("c", 300), entry("a", 100)] }))).toBe(300);
    expect(latestDigest(state({ entries: [] }))).toBe(0);
  });
});

describe("points par importance", () => {
  it("à traiter, puis important, puis à savoir, dans l’ordre du modèle à l’intérieur d’un groupe", () => {
    const groups = groupItems([
      item("info 1", "info"),
      item("important 1", "important"),
      item("action 1", "act"),
      item("info 2", "info"),
      item("action 2", "act"),
    ]);
    expect(groups.map((g) => [g.label, g.items.map((i) => i.title)])).toEqual([
      ["À traiter", ["action 1", "action 2"]],
      ["Important", ["important 1"]],
      ["À savoir", ["info 1", "info 2"]],
    ]);
  });

  it("un groupe sans point n’apparaît pas", () => {
    expect(groupItems([item("info", "info"), item("action", "act")]).map((g) => g.importance)).toEqual(["act", "info"]);
    expect(groupItems([])).toEqual([]);
  });

  it("un point d’une importance inconnue reste affiché, dans « À savoir »", () => {
    const groups = groupItems([item("étrange", "urgent" as DigestItem["importance"]), item("info", "info"), item("action", "act")]);
    expect(groups.map((g) => [g.label, g.items.map((i) => i.title)])).toEqual([
      ["À traiter", ["action"]],
      ["À savoir", ["étrange", "info"]],
    ]);
  });
});

describe("titres et textes venus d’ailleurs", () => {
  it("un titre vide ou sans caractère visible devient « Sans titre »", () => {
    expect(digestTitle("Point d’étape")).toBe("Point d’étape");
    for (const title of ["", "   ", "\u200b\u2060", "\u2800\u3164", "\n\t"]) expect(digestTitle(title)).toBe("Sans titre");
    expect(digestTitle(undefined as unknown as string)).toBe("Sans titre");
  });

  it("un texte trop long est coupé entre deux caractères lus, jamais au milieu d’un", () => {
    expect(clip("court", 10)).toBe("court");
    expect(clip("abcdefghij", 10)).toBe("abcdefghij");
    expect(clip("abcdefghijk", 10)).toBe("abcdefghij…");
    // Un emoji à cheval sur la coupe part en entier, et l’espace qui le précédait aussi.
    expect(clip("abcdefghi😀suite", 10)).toBe("abcdefghi…");
    expect(clip("abcdefgh 😀suite", 10)).toBe("abcdefgh…");
  });

  it("un emoji composé à cheval sur la coupe part en entier : drapeau, profession, couleur de peau", () => {
    expect(clip("abcdefgh\u{1F1EB}\u{1F1F7}suite", 10)).toBe("abcdefgh…");
    expect(clip("abcdefg\u{1F469}\u200d\u{1F4BB}suite", 10)).toBe("abcdefg…");
    expect(clip("abcdefgh\u{1F44D}\u{1F3FD}suite", 10)).toBe("abcdefgh…");
    // Entier avant la coupe, il reste.
    expect(clip("abcdef\u{1F1EB}\u{1F1F7}suite", 10)).toBe("abcdef\u{1F1EB}\u{1F1F7}…");
  });

  it("une lettre ne perd pas son accent à la coupe", () => {
    // « é » écrit en deux caractères, la lettre puis son accent.
    expect(clip("abcdefghie\u0301suite", 10)).toBe("abcdefghi…");
    expect(clip("abcdefghe\u0301suite", 10)).toBe("abcdefghe\u0301…");
  });

  it("un extrait démesuré est borné avant son aperçu, qui coûte le carré de sa longueur", () => {
    const bounded = clip("[".repeat(60_000), EXCERPT_MAX);
    expect(bounded.length).toBe(EXCERPT_MAX + 1);
    expect(quotePreview(bounded).length).toBeLessThanOrEqual(EXCERPT_MAX + 1);
  });

  it("l’erreur du service du modèle est bornée dans la ligne d’état", () => {
    const page = `<html>${"x".repeat(12_000)}</html>`;
    const line = digestStatus({ ...NO_DIGEST, enabled: true, hasKey: true, lastRun: { ts: 0, error: page, found: false } }, null, 0);
    expect(line.error).toBe(true);
    expect(line.text.length).toBeLessThan(600);
    expect(line.text.endsWith("…")).toBe(true);
    expect(line.text.startsWith("La dernière synthèse a échoué\u00a0: <html>xxx")).toBe(true);
  });
});

describe("volume et période d’une synthèse", () => {
  it("accorde messages et canaux", () => {
    expect(coverage(entry("a", 0))).toBe("42 messages dans 6 canaux");
    expect(coverage(entry("a", 0, { messages: 1, rooms: 1 }))).toBe("1 message dans 1 canal");
  });

  it("dans la journée, le jour une seule fois ; sinon les deux jours", () => {
    expect(period(entry("a", 0, { from: at(22, 9, 30), to: at(22, 11, 45) }))).toBe("le 22 décembre, de 09:30 à 11:45");
    expect(period(entry("a", 0, { from: at(21, 17, 30), to: at(22, 9, 30) }))).toBe(
      "du 21 décembre à 17:30 au 22 décembre à 09:30",
    );
  });
});

describe("ligne d’état", () => {
  const now = at(22, 15);

  it("la dernière vérification, avec « rien à signaler » quand elle n’a rien trouvé", () => {
    expect(digestStatus(state({ lastRun: { ts: at(22, 14, 5), error: null, found: true } }), null, now)).toEqual({
      text: "Dernière vérification à 14:05.",
      error: false,
    });
    expect(digestStatus(state({ lastRun: { ts: at(22, 14, 5), error: null, found: false } }), null, now)).toEqual({
      text: "Dernière vérification à 14:05, rien à signaler.",
      error: false,
    });
  });

  it("un autre jour, la date est dite", () => {
    expect(digestStatus(state({ lastRun: { ts: at(21, 18), error: null, found: true } }), null, now).text).toBe(
      "Dernière vérification le 21 décembre à 18:00.",
    );
  });

  it("une exécution arrêtée (réglages, clé, canaux changés) n'est pas un échec", () => {
    const stopped = { text: "La dernière synthèse a été arrêtée\u00a0: ses réglages, sa clé ou ses canaux ont changé.", error: false };
    expect(digestStatus(state(), DIGEST_STOPPED, now)).toEqual(stopped);
    expect(digestStatus(state({ lastRun: { ts: at(22, 14), error: DIGEST_STOPPED, found: false } }), null, now)).toEqual(stopped);
    // La phrase est celle du moteur, à la lettre (`run.rs`).
    expect(DIGEST_STOPPED).toBe("La synthèse a été arrêtée.");
  });

  it("activée sans clé confirmée : dit avant tout échec que rien ne s'écrira, et propose la clé", () => {
    const noKey = { text: NO_KEY_STATUS, error: true, needsKey: true };
    expect(NO_KEY_STATUS).toBe("Aucune clé n’est confirmée pour cette adresse\u00a0: la Synthèse ne peut rien écrire.");
    expect(digestStatus(state({ hasKey: false }), null, now)).toEqual(noKey);
    // Ni une vérification réussie ni l'échec faute de clé ne le cachent.
    expect(digestStatus(state({ hasKey: false, lastRun: { ts: at(22, 14), error: null, found: true } }), null, now)).toEqual(noKey);
    expect(digestStatus(state({ hasKey: false }), NO_CONFIRMED_KEY, now)).toEqual(noKey);
    // La fenêtre de confirmation attend l'agent.
    expect(digestStatus(state({ hasKey: false, pendingAddress: "https://modeles.exemple.fr" }), null, now)).toEqual({
      text: KEY_WAITING_STATUS,
      error: true,
      needsKey: true,
    });
    // Pas activée : la vue n'existe pas, rien à dire de la clé.
    expect(digestStatus(state({ enabled: false, hasKey: false }), null, now).needsKey).toBeUndefined();
  });

  it("l'échec faute de clé, la clé confirmée depuis : la ligne dit qu'« Actualiser » relance ; un autre échec reste dit", () => {
    expect(NO_CONFIRMED_KEY).toBe(
      "Aucune clé n'est confirmée pour cette adresse\u00a0: confirmez l'adresse et saisissez la clé dans la fenêtre de confirmation.",
    );
    const confirmed = { text: "Une clé est confirmée\u00a0: «\u00a0Actualiser\u00a0» relance la synthèse.", error: false };
    expect(digestStatus(state(), NO_CONFIRMED_KEY, now)).toEqual(confirmed);
    expect(digestStatus(state({ lastRun: { ts: at(22, 14), error: NO_CONFIRMED_KEY, found: false } }), null, now)).toEqual(confirmed);
    expect(digestStatus(state(), "Le service refuse la clé.", now)).toEqual({
      text: "La dernière synthèse a échoué\u00a0: Le service refuse la clé.",
      error: true,
    });
  });

  it("clé confirmée sans modèle : dit avant tout échec que rien ne s'écrira, et propose de le choisir (#1670)", () => {
    const unset = { service: { baseUrl: "https://modeles.exemple.fr", model: "", effort: null } } as DigestState["config"];
    const noModel = { text: NO_MODEL_STATUS, error: true, needsModel: true };
    expect(NO_MODEL_STATUS).toBe("Aucun modèle n’est choisi\u00a0: la Synthèse ne peut rien écrire.");
    expect(digestStatus(state({ config: unset }), null, now)).toEqual(noModel);
    expect(digestStatus(state({ config: unset, lastRun: { ts: at(22, 14), error: NO_MODEL, found: false } }), null, now)).toEqual(noModel);
    // Une autre clé attend sa fenêtre : celle d'avant sert encore, et rien ne s'écrit sans modèle.
    expect(digestStatus(state({ config: unset, pendingAddress: "https://modeles.exemple.fr" }), null, now)).toEqual(noModel);
    // La clé d'abord : elle peut encore apporter le modèle.
    expect(digestStatus(state({ config: unset, hasKey: false }), null, now)).toMatchObject({ needsKey: true });
    expect(lacksModel(state({ config: unset, enabled: false }))).toBe(false);
    // Choisi depuis, l'échec ne dit plus rien de vrai. La phrase est celle du moteur, à la lettre (`run.rs`).
    expect(NO_MODEL).toBe("Aucun modèle n'est choisi\u00a0: choisissez-en un dans les réglages de la Synthèse.");
    expect(digestStatus(state(), NO_MODEL, now)).toEqual({
      text: "Un modèle est choisi\u00a0: «\u00a0Actualiser\u00a0» relance la synthèse.",
      error: false,
    });
  });

  it("jamais vérifié", () => {
    expect(digestStatus(state(), null, now)).toEqual({ text: "Aucune vérification pour l’instant.", error: false });
  });

  it("l’erreur de la dernière exécution, et celle d’« Actualiser » d’abord", () => {
    const failed = state({ lastRun: { ts: at(22, 14), error: "le service ne répond pas.", found: false } });
    expect(digestStatus(failed, null, now)).toEqual({
      text: "La dernière synthèse a échoué\u00a0: le service ne répond pas.",
      error: true,
    });
    expect(digestStatus(failed, "clé refusée.", now)).toEqual({
      text: "La dernière synthèse a échoué\u00a0: clé refusée.",
      error: true,
    });
    expect(digestStatus(state({ lastRun: { ts: at(22, 14), error: null, found: true } }), "clé refusée.", now).error).toBe(true);
  });

  it("pendant l’exécution, l’erreur précédente ne s’affiche plus", () => {
    const running = state({ running: true, lastRun: { ts: at(22, 14), error: "le service ne répond pas.", found: false } });
    expect(digestStatus(running, "clé refusée.", now)).toEqual({ text: "Synthèse en cours…", error: false });
  });
});

describe("réponse du moteur", () => {
  it("un état bien formé passe tel quel", () => {
    const digest = state({ entries: [entry("a", 100)], seen: 100 });
    expect(checkedDigest(digest)).toBe(digest);
  });

  it("une synthèse sans ses points, ou un point sans ses sources, est une erreur", () => {
    const whole = { ...entry("a", 100), items: [{ ...item("point", "info"), sources: [] }] };
    expect(checkedDigest(state({ entries: [whole] })).entries).toHaveLength(1);
    const noItems = { ...entry("a", 100), items: undefined };
    const noSources = { ...entry("a", 100), items: [{ ...item("point", "info"), sources: undefined }] };
    for (const broken of [noItems, noSources, null]) {
      expect(() => checkedDigest({ ...state(), entries: [broken] })).toThrow("réponse du moteur illisible.");
    }
  });

  it("une erreur de la dernière exécution qui n’est pas un texte est une erreur de forme", () => {
    const run = (error: unknown) => ({ ...state(), lastRun: { ts: 100, error, found: false } });
    expect(checkedDigest(run(null)).lastRun?.error).toBeNull();
    expect(checkedDigest(run("le service ne répond pas.")).lastRun?.error).toBe("le service ne répond pas.");
    expect(checkedDigest(state({ lastRun: null })).lastRun).toBeNull();
    for (const error of [502, { code: 502 }, ["x"], true, undefined]) {
      expect(() => checkedDigest(run(error))).toThrow("réponse du moteur illisible.");
    }
    for (const lastRun of [undefined, "échec", 3]) {
      expect(() => checkedDigest({ ...state(), lastRun })).toThrow("réponse du moteur illisible.");
    }
  });

  it("une source dont un texte manque est une erreur de forme", () => {
    const source = { roomId: "!a:b", roomName: "général", eventId: "$1", threadRoot: null, sender: "@a:b", senderName: "Ada", ts: 50, excerpt: "Bonjour" };
    const point = (over: Record<string, unknown>) => ({ ...item("point", "info"), sources: [source, { ...source, ...over } as never] });
    const sound = point({});
    const whole = { ...entry("a", 100), items: [sound] };
    // La source relue est toujours la seconde : derrière une source saine, un point sain ou une synthèse saine.
    const places: Record<string, (over: Record<string, unknown>) => DigestState> = {
      "seconde source": (over) => state({ entries: [{ ...entry("a", 100), items: [point(over)] }] }),
      "second point": (over) => state({ entries: [{ ...entry("a", 100), items: [sound, point(over)] }] }),
      "seconde synthèse": (over) => state({ entries: [whole, { ...entry("b", 200), items: [point(over)] }] }),
    };
    for (const [place, withSource] of Object.entries(places)) {
      const last = checkedDigest(withSource({})).entries.slice(-1)[0].items.slice(-1)[0];
      expect(last.sources, place).toEqual([source, source]);
      // Un texte vide reste un texte : l’écran sait le montrer.
      expect(checkedDigest(withSource({ roomName: "" })).entries.length, place).toBeGreaterThan(0);
      for (const field of ["roomName", "sender", "senderName", "excerpt"]) {
        for (const value of [null, undefined, 7, {}]) {
          expect(() => checkedDigest(withSource({ [field]: value })), `${place}, ${field} = ${JSON.stringify(value)}`).toThrow(
            "réponse du moteur illisible.",
          );
        }
      }
    }
  });

  it("un état sans le compte dont il est est une erreur de forme", () => {
    expect(checkedDigest(state({ userId: "@a:exemple.fr" })).userId).toBe("@a:exemple.fr");
    for (const userId of [undefined, null, 7]) {
      expect(() => checkedDigest({ ...state(), userId })).toThrow("réponse du moteur illisible.");
    }
  });

  it("une réponse sans synthèses ni repère est une erreur, pas un état vide", () => {
    for (const reply of [undefined, null, "non", {}, { entries: [] }, { entries: "x", seen: 0 }, { seen: 0 }]) {
      expect(() => checkedDigest(reply)).toThrow("réponse du moteur illisible.");
    }
  });
});

describe("canaux de la Synthèse dans l’état du moteur (#1023)", () => {
  const full = (over: Record<string, unknown> = {}) => ({
    ...state(),
    hasKey: false,
    pendingAddress: "https://modeles.exemple.fr/v1",
    joinedRooms: [
      { roomId: "!a:exemple.org", exclusion: null },
      { roomId: "!d:exemple.org", exclusion: "direct" },
      { roomId: "!e:exemple.org", exclusion: "external" },
      { roomId: "!n:exemple.org", exclusion: "notJoined" },
      { roomId: "!s:exemple.org", exclusion: "space" },
      { roomId: "!u:exemple.org", exclusion: "unknownRule" },
    ],
    pendingRooms: ["!b:exemple.org"],
    excludedRooms: [{ roomId: "!d:exemple.org", reason: "direct" }],
    ...over,
  });

  it("NO_DIGEST porte les nouveaux champs, vides", () => {
    expect(NO_DIGEST).toMatchObject({ pendingAddress: null, joinedRooms: [], pendingRooms: [], excludedRooms: [] });
    expect(checkedDigest(NO_DIGEST)).toBe(NO_DIGEST);
  });

  it("un état complet est accepté, tel quel", () => {
    const reply = full();
    expect(checkedDigest(reply)).toBe(reply);
    expect(checkedDigest(full({ pendingAddress: null })).pendingAddress).toBeNull();
  });

  it("des listes de canaux illisibles sont une erreur, pas un canal lu", () => {
    const broken: [string, Record<string, unknown>][] = [
      ["joinedRooms absent", { joinedRooms: undefined }],
      ["joinedRooms pas un tableau", { joinedRooms: {} }],
      ["une exclusion inconnue", { joinedRooms: [{ roomId: "!a:exemple.org", exclusion: "private" }] }],
      ["une exclusion absente", { joinedRooms: [{ roomId: "!a:exemple.org" }] }],
      ["un identifiant qui n’est pas un texte", { joinedRooms: [{ roomId: 3, exclusion: null }] }],
      ["un salon nul", { joinedRooms: [null] }],
      ["pendingRooms absent", { pendingRooms: undefined }],
      ["pendingRooms non textuel", { pendingRooms: [3] }],
      ["excludedRooms absent", { excludedRooms: undefined }],
      ["une raison inconnue", { excludedRooms: [{ roomId: "!d:exemple.org", reason: "private" }] }],
      ["une raison nulle", { excludedRooms: [{ roomId: "!d:exemple.org", reason: null }] }],
      ["pendingAddress non textuel", { pendingAddress: 42 }],
      ["pendingAddress absent", { pendingAddress: undefined }],
    ];
    for (const [what, over] of broken) expect(() => checkedDigest(full(over)), what).toThrow("réponse du moteur illisible.");
  });

  it("chaque raison d’exclusion a sa phrase", () => {
    expect(exclusionText("notJoined")).toBe("vous ne l’avez pas rejoint");
    expect(exclusionText("space")).toBe("c’est un espace, pas un canal");
    expect(exclusionText("direct")).toBe("message direct, jamais lu");
    expect(exclusionText("external")).toBe("ouvert aux externes, jamais lu");
    expect(exclusionText("unknownRule")).toBe("règle d’accès pas encore connue");
  });
});
