// Recherche dans les messages (#178) : filtres, libellés, extraits.

import { describe, expect, it } from "vitest";
import { countLabel, hasQuery, mentionsOnly, nameScore, searchHits, since, snippet } from "./search";
import { NO_FILTERS, type State } from "./store";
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
