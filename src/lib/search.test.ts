// Recherche dans les messages (#178) : filtres, libellés, extraits.

import { describe, expect, it } from "vitest";
import {
  countLabel,
  filterBeingTyped,
  hasQuery,
  indexLabel,
  mentionsOnly,
  nameScore,
  parseDay,
  parseQuery,
  queryText,
  searchHits,
  shownText,
  since,
  snippet,
  stoppedLabel,
  stoppedShort,
} from "./search";
import { indexKey, NO_FILTERS, type State } from "./store";
import type { Message } from "./types";

const NOW = Date.UTC(2026, 11, 13, 9, 0);
const DAY = 24 * 3600 * 1000;

function msg(id: string, extra: Partial<Message> = {}): Message {
  return {
    id,
    eventId: `$${id}`,
    sender: "@karim:exemple.fr",
    senderName: "Karim Benali",
    senderAvatar: null,
    ts: NOW,
    body: `Texte ${id}`,
    html: null,
    kind: "text",
    attachment: null,
    own: false,
    highlighted: false,
    edited: false,
    reactions: [],
    thread: null,
    sendState: null,
    readers: [],
    readersCount: 0,
    ...extra,
  };
}

// `searchHits` ne lit que les fils chargés : un état réduit suffit.
const state = {
  timelines: {
    "!a:exemple.fr": {
      items: [
        msg("1", { body: "Réunion de migration demain", ts: NOW - 2 * DAY }),
        msg("2", { body: "La MIGRATION avance", ts: NOW - DAY, highlighted: true }),
        msg("3", { body: "migration : c’est moi", own: true, highlighted: true }),
        msg("4", { body: "a rejoint le salon", kind: "membership" }),
      ],
    },
    "!b:exemple.fr": {
      items: [msg("5", { body: "Rien à voir", sender: "@lea:exemple.fr", ts: NOW - 40 * DAY, highlighted: true })],
    },
  },
} as unknown as State;

const ids = (f: Partial<typeof NO_FILTERS>) => searchHits(state, { ...NO_FILTERS, ...f }, 100, NOW).map((h) => h.m.id);

describe("searchHits", () => {
  it("cherche sans accents ni majuscules, du plus récent au plus ancien", () => {
    expect(ids({ text: "migration" })).toEqual(["3", "2", "1"]);
    expect(ids({ text: "réunion" })).toEqual(["1"]);
  });

  it("ne cherche rien sous deux caractères, ni dans les arrivées", () => {
    expect(ids({ text: "m" })).toEqual([]);
    expect(ids({ text: "rejoint" })).toEqual([]);
  });

  it("Mentions de moi : les messages des autres qui vous citent, même sans texte", () => {
    expect(ids({ mentions: true })).toEqual(["2", "5"]);
    expect(ids({ mentions: true, text: "migration" })).toEqual(["2"]);
  });

  it("filtre par canal, par auteur et par date", () => {
    expect(ids({ mentions: true, room: "!b:exemple.fr" })).toEqual(["5"]);
    expect(ids({ mentions: true, sender: "@lea:exemple.fr" })).toEqual(["5"]);
    expect(ids({ mentions: true, date: "month" })).toEqual(["2"]);
    expect(ids({ text: "migration", date: "week" })).toEqual(["3", "2", "1"]);
  });
});

describe("filtres tapés, comme dans Mattermost (#670)", () => {
  it("sépare les filtres, les expressions entre guillemets et les mots", () => {
    expect(parseQuery('de:karim dans:"atlas dev" "MIGRATION avance" demain')).toEqual({
      filters: [
        { prefix: "de", value: "karim" },
        { prefix: "dans", value: "atlas dev" },
      ],
      terms: ["migration avance", "demain"],
    });
    expect(parseQuery("apres:2026-12-01 avant:hier").filters).toEqual([
      { prefix: "après", value: "2026-12-01" },
      { prefix: "avant", value: "hier" },
    ]);
  });

  it("repère le filtre en cours de frappe, au bout du texte", () => {
    expect(filterBeingTyped("réunion de:ka")).toEqual({ prefix: "de", value: "ka", start: 8 });
    expect(filterBeingTyped("dans:")).toEqual({ prefix: "dans", value: "", start: 0 });
    expect(filterBeingTyped("de:karim réunion")).toBeNull();
  });

  it("lit un jour : AAAA-MM-JJ, JJ/MM/AAAA, aujourd’hui, hier ; refuse le reste", () => {
    const now = new Date(2026, 11, 13, 9, 0).getTime();
    expect(parseDay("2026-12-01", now)).toBe("2026-12-01");
    expect(parseDay("1/12/2026", now)).toBe("2026-12-01");
    expect(parseDay("aujourd’hui", now)).toBe("2026-12-13");
    expect(parseDay("hier", now)).toBe("2026-12-12");
    expect(parseDay("2026-02-30", now)).toBeNull();
    expect(parseDay("bientôt", now)).toBeNull();
  });

  it("chaque mot doit y être, une expression entre guillemets d’un seul tenant", () => {
    expect(ids({ text: "migration demain" })).toEqual(["1"]);
    expect(ids({ text: '"demain migration"' })).toEqual([]);
    expect(ids({ text: '"migration demain"' })).toEqual(["1"]);
  });

  it("de:, dans:, avant:, après: et le: filtrent, seuls ou avec du texte", () => {
    expect(ids({ text: "de:lea" })).toEqual(["5"]);
    expect(ids({ text: "dans:!b:exemple.fr" })).toEqual(["5"]);
    // Le nom d’un canal remplacé (#1139) trouve aussi ses messages d’avant.
    const replaced = { ...state, replaced: [{ id: "!b:exemple.fr", name: "projet" }] } as unknown as State;
    expect(searchHits(replaced, { ...NO_FILTERS, text: "dans:projet" }, NOW).map((h) => h.m.id)).toEqual(["5"]);
    const day = (offset: number) => {
      const d = new Date(NOW + offset * DAY);
      return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
    };
    expect(ids({ text: `migration le:${day(-1)}` })).toEqual(["2"]);
    expect(ids({ text: `migration avant:${day(-1)}` })).toEqual(["1"]);
    expect(ids({ text: `migration après:${day(-2)}` })).toEqual(["3", "2"]);
    expect(ids({ before: day(-1), text: "migration" })).toEqual(["1"]);
    expect(hasQuery({ ...NO_FILTERS, text: "de:lea" })).toBe(true);
    expect(hasQuery({ ...NO_FILTERS, text: "de:" })).toBe(false);
  });
});

describe("Mentions récentes (#629)", () => {
  const journal = (key: string, ts: number, roomId = "!c:exemple.fr") => ({
    key,
    roomId,
    threadRoot: null,
    sender: "@lea:exemple.fr",
    senderName: "Léa",
    senderAvatar: null,
    body: `@moi ${key}`,
    ts,
  });
  const withLog = { ...state, mentionLog: [journal("$6", NOW - 3 * DAY), journal("$2", NOW - DAY, "!a:exemple.fr")] } as State;
  const found = (f: Partial<typeof NO_FILTERS>) =>
    searchHits(withLog, { ...NO_FILTERS, ...f }, 100, NOW).map((h) => h.m.eventId);

  it("le journal de l'appareil complète les messages chargés, sans doublon", () => {
    expect(found({ mentions: true })).toEqual(["$2", "$6", "$5"]);
  });

  it("les filtres valent aussi pour le journal, et il ne sert qu'aux mentions", () => {
    expect(found({ mentions: true, room: "!c:exemple.fr" })).toEqual(["$6"]);
    expect(found({ mentions: true, text: "migration" })).toEqual(["$2"]);
    // Sans « Mentions de moi », seuls les messages chargés : pas « @moi $6 » du journal.
    expect(found({ text: "moi" })).toEqual(["$3"]);
  });
});

describe("Index de l’appareil (#672)", () => {
  const saved = (key: string, ts: number, body: string, roomId = "!c:exemple.fr") => ({
    key,
    roomId,
    threadRoot: null,
    sender: "@lea:exemple.fr",
    senderName: "Léa",
    senderAvatar: null,
    body,
    ts,
  });
  // Ce que l'index a répondu pour ces mots : un vieux message, et un déjà chargé.
  const withIndex = (text: string) =>
    ({
      ...state,
      indexHits: {
        key: indexKey(queryText(text), null),
        hits: [saved("$7", NOW - 60 * DAY, "Ancienne migration"), saved("$2", NOW - DAY, "La MIGRATION avance", "!a:exemple.fr")],
        partial: false,
      },
    }) as State;
  const found = (s: State, f: Partial<typeof NO_FILTERS>) =>
    searchHits(s, { ...NO_FILTERS, ...f }, 100, NOW).map((h) => h.m.eventId);

  it("ajoute aux messages chargés ceux de l’index, sans doublon", () => {
    expect(found(withIndex("migration"), { text: "migration" })).toEqual(["$3", "$2", "$1", "$7"]);
  });

  it("seulement pour les mots demandés, et sous les mêmes filtres", () => {
    // Une réponse pour d'autres mots, arrivée trop tard : laissée.
    expect(found(withIndex("réunion"), { text: "migration" })).toEqual(["$3", "$2", "$1"]);
    expect(found(withIndex("migration"), { text: "migration de:lea" })).toEqual(["$7"]);
    expect(found(withIndex("migration"), { text: "migration", date: "month" })).toEqual(["$3", "$2", "$1"]);
  });
});

describe("fichiers (#1829)", () => {
  const file = (name: string) => ({ name, size: 2048, mimetype: null, width: null, height: null });
  const withFiles = {
    timelines: {
      "!a:exemple.fr": {
        items: [
          msg("1", { kind: "file", body: "budget.ods", attachment: file("budget.ods"), ts: NOW - 3 * DAY }),
          msg("2", { kind: "file", body: "Version de Sophie", attachment: file("Tableau budget.xlsx"), ts: NOW - 2 * DAY }),
          msg("3", { body: "Le budget est prêt", ts: NOW - DAY }),
        ],
      },
    },
    channels: [],
    indexHits: {
      key: indexKey("budget", null, true),
      hits: [
        {
          key: "$9",
          roomId: "!b:exemple.fr",
          threadRoot: null,
          sender: "@lea:exemple.fr",
          senderName: "Léa",
          body: "Pour lundi",
          ts: NOW - 60 * DAY,
          attachment: file("Budget-2025.pdf"),
        },
      ],
      partial: false,
    },
  } as unknown as State;
  const found = (f: Partial<typeof NO_FILTERS>) => searchHits(withFiles, { ...NO_FILTERS, ...f }, 100, NOW).map((h) => h.m.eventId);

  it("par leur nom, même derrière une légende, ou par leur légende", () => {
    expect(found({ text: "budget", files: true })).toEqual(["$2", "$1", "$9"]);
    expect(found({ text: "sophie", files: true })).toEqual(["$2"]);
    expect(found({ text: "prêt", files: true })).toEqual([]);
  });

  it("sous les mêmes filtres que les messages", () => {
    expect(found({ text: "budget de:lea", files: true })).toEqual(["$9"]);
    expect(found({ text: "budget", files: true, date: "month" })).toEqual(["$2", "$1"]);
  });

  it("la recherche de messages trouve aussi un fichier par son nom, sans les réponses de l’autre", () => {
    expect(found({ text: "budget" })).toEqual(["$3", "$2", "$1"]);
  });

  it("le nom, puis la légende ; le nombre parle de fichiers", () => {
    const shown = searchHits(withFiles, { ...NO_FILTERS, text: "budget", files: true }, 100, NOW).map((h) => shownText(h.m));
    expect(shown).toEqual(["Tableau budget.xlsx · Version de Sophie", "budget.ods", "Budget-2025.pdf · Pour lundi"]);
    const f = { ...NO_FILTERS, text: "budget", files: true };
    expect([countLabel(f, 0), countLabel(f, 1), countLabel(f, 100)]).toEqual(["Aucun fichier", "1 fichier", "Les 100 fichiers les plus récents"]);
  });
});

describe("recherche arrêtée avant la fin (#1829)", () => {
  const f = { ...NO_FILTERS, text: "projet", files: true };
  const answer = (partial: boolean, text = "projet") =>
    ({ indexHits: { key: indexKey(text, null, true), hits: [], partial } }) as Pick<State, "indexHits">;

  it("se dit pour ces mots seulement, et pas quand le nombre dit déjà « les plus récents »", () => {
    expect(stoppedShort(answer(true), f, 0)).toBe(true);
    expect(stoppedShort(answer(true), f, 3)).toBe(true);
    expect(stoppedShort(answer(true), f, 100)).toBe(false);
    expect(stoppedShort(answer(false), f, 0)).toBe(false);
    expect(stoppedShort(answer(true, "budget"), f, 0)).toBe(false);
    expect(stoppedShort({ indexHits: null }, f, 0)).toBe(false);
  });

  it("le nombre le dit aussi, et le conseil ne propose que ce qui aide", () => {
    expect(countLabel(f, 0, true)).toBe("Aucun fichier · recherche incomplète");
    expect(countLabel(f, 3, true)).toBe("3 fichiers · recherche incomplète");
    expect(stoppedLabel(f)).toContain("Ajoutez un mot, ou choisissez un canal avec « Dans ».");
    expect(stoppedLabel({ ...f, room: "!a:exemple.fr" })).not.toContain("canal");
  });
});

describe("libellés", () => {
  it("compte les messages trouvés, ou dit quoi taper", () => {
    expect(countLabel(NO_FILTERS, 0)).toBe("Tapez au moins deux caractères");
    expect(countLabel({ ...NO_FILTERS, text: "mi" }, 0)).toBe("Aucun message");
    expect(countLabel({ ...NO_FILTERS, text: "mi" }, 1)).toBe("1 message");
    expect(countLabel({ ...NO_FILTERS, text: "mi" }, 100)).toBe("Les 100 messages les plus récents");
  });

  it("reconnaît la vue Mentions", () => {
    expect(hasQuery({ ...NO_FILTERS, mentions: true })).toBe(true);
    expect(mentionsOnly({ ...NO_FILTERS, mentions: true })).toBe(true);
    expect(mentionsOnly({ ...NO_FILTERS, mentions: true, text: "projet" })).toBe(false);
  });

  it("commence aujourd’hui à minuit", () => {
    const start = new Date(since("today", NOW));
    expect([start.getHours(), start.getMinutes()]).toEqual([0, 0]);
    expect(since("all", NOW)).toBe(0);
  });
});

describe("extraits et noms", () => {
  it("garde le passage trouvé au milieu d’un long message", () => {
    const long = `${"avant ".repeat(30)}le mot cherché ${"après ".repeat(30)}`;
    const cut = snippet(long, "cherche", 40);
    expect(cut.startsWith("…")).toBe(true);
    expect(cut.endsWith("…")).toBe(true);
    expect(cut).toContain("cherché");
  });

  it("classe les noms : début, début d’un mot, ailleurs", () => {
    expect(nameScore("migration-tchap", "mig")).toBe(3);
    expect(nameScore("migration-tchap", "tch")).toBe(2);
    expect(nameScore("migration-tchap", "rat")).toBe(1);
    expect(nameScore("migration-tchap", "xyz")).toBe(0);
  });
});

describe("note de l'index (#672, #736)", () => {
  it("un index impossible sur le disque est dit indisponible, sans avancement", () => {
    const label = indexLabel({ kind: "unavailable" }, false);
    expect(label).toMatch(/^Index de l’historique indisponible/);
    expect(label).not.toMatch(/Indexation/);
  });

  it("« en cours » la première fois seulement ; ensuite, ce qui s’ajoute encore (#1078)", () => {
    const building = indexLabel({ kind: "building" }, false);
    const updating = indexLabel({ kind: "updating" }, false);
    const ready = indexLabel({ kind: "ready" }, false);
    expect(building).toMatch(/^Indexation de l’historique en cours/);
    expect(updating).toBe(`${ready} Les messages reçus pendant qu’Alpaga était fermé s’y ajoutent peu à peu.`);
    expect(updating).not.toMatch(/en cours|Indexation/);
    expect(ready).toMatch(/environ trois mois d’historique/);
  });
});
