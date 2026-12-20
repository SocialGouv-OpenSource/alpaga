// « Regrouper les non-lus en tête » (#649) : la section « Non lus » de la barre latérale.

import { describe, expect, it } from "vitest";
import { buildSections } from "../components/Navigation";
import type { Channel } from "./types";

const TEAM = "!equipe:exemple.fr";

const channel = (id: string, over: Partial<Channel> = {}): Channel => ({
  id,
  teamIds: [TEAM],
  name: id,
  avatar: null,
  kind: "team",
  peer: null,
  external: null,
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
  ...over,
});

const channels = [
  channel("a-lu"),
  channel("b-non-lu", { unread: true, order: 2 }),
  channel("c-mention", { unread: true, mentions: 1, order: 3 }),
  channel("d-favori-non-lu", { favourite: true, unread: true, order: 1 }),
  channel("e-invitation", { invited: true, unread: true }),
];
const ORDER = ["channels", "dms"];
const ids = (unreadFirst: { kept: string | null } | null) =>
  Object.fromEntries(
    buildSections(channels, TEAM, [], ORDER, [], unreadFirst).map((s) => [s.id, s.items.map((c) => c.id)]),
  );

describe("non-lus en tête (#649)", () => {
  it("coupé : chaque canal reste dans sa section", () => {
    const sections = ids(null);
    expect(sections.unread).toBeUndefined();
    expect(sections.channels).toEqual(["a-lu", "b-non-lu", "c-mention"]);
  });

  it("activé : « Non lus » sous les Favoris, mentions en premier, sans les invitations", () => {
    const sections = buildSections(channels, TEAM, [], ORDER, [], { kept: null });
    expect(sections.map((s) => s.id)).toEqual(["invites", "unread", "channels", "dms"]);
    const byId = ids({ kept: null });
    expect(byId.unread).toEqual(["c-mention", "d-favori-non-lu", "b-non-lu"]);
    expect(byId.channels).toEqual(["a-lu"]);
    expect(byId.invites).toEqual(["e-invitation"]);
  });

  it("le canal ouvert, lu pendant qu'on le lit, reste dans « Non lus »", () => {
    expect(ids({ kept: "a-lu" }).unread).toContain("a-lu");
    expect(ids({ kept: "a-lu" }).channels).toEqual([]);
  });
});
