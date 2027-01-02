// « Regrouper les non-lus en tête » (#649) : la section « Non lus » de la barre latérale.

import { describe, expect, it } from "vitest";
import { buildSections, dropPlacement, withDropZones, withTeamInvites } from "../components/Navigation";
import { canHide, type HeldPlace } from "./store";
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
  channel("f-favori-lu", { favourite: true }),
];
const ORDER = ["channels", "dms"];
const ids = (unreadFirst: { held: Record<string, HeldPlace> } | null) =>
  Object.fromEntries(
    buildSections(channels, TEAM, [], ORDER, [], unreadFirst).map((s) => [s.id, s.items.map((c) => c.id)]),
  );

describe("non-lus en tête (#649)", () => {
  it("coupé : chaque canal reste dans sa section", () => {
    const sections = ids(null);
    expect(sections.unread).toBeUndefined();
    expect(sections.channels).toEqual(["a-lu", "b-non-lu", "c-mention"]);
  });

  it("activé : « Non lus » sous les Invitations, au-dessus des Favoris, mentions en premier (#766)", () => {
    const sections = buildSections(channels, TEAM, [], ORDER, [], { held: {} });
    expect(sections.map((s) => s.id)).toEqual(["invites", "unread", "fav", "channels", "dms"]);
    expect(ids({ held: {} }).fav).toEqual(["f-favori-lu"]);
    const byId = ids({ held: {} });
    expect(byId.unread).toEqual(["c-mention", "d-favori-non-lu", "b-non-lu"]);
    expect(byId.channels).toEqual(["a-lu"]);
    expect(byId.invites).toEqual(["e-invitation"]);
  });

  it("le canal ouvert, lu pendant qu'on le lit, reste dans « Non lus »", () => {
    expect(ids({ held: { "a-lu": true } }).unread).toContain("a-lu");
    expect(ids({ held: { "a-lu": true } }).channels).toEqual([]);
  });

  it("un canal devenu non lu sous les yeux reste dans sa section jusqu'au prochain canal ouvert (#857)", () => {
    const byId = ids({ held: { "b-non-lu": false } });
    expect(byId.unread).not.toContain("b-non-lu");
    expect(byId.channels).toEqual(["a-lu", "b-non-lu"]);
  });

  it("un canal mentionné, lu une fois ouvert, garde son rang en tête de « Non lus » (#857)", () => {
    const lu = channels.map((c) => (c.id === "c-mention" ? { ...c, unread: false, mentions: 0 } : c));
    const rangs = (held: Record<string, HeldPlace>) =>
      buildSections(lu, TEAM, [], ORDER, [], { held }).find((x) => x.id === "unread")!.items.map((c) => c.id);
    expect(rangs({ "c-mention": "mention" })).toEqual(["c-mention", "d-favori-non-lu", "b-non-lu"]);
    expect(rangs({})).toEqual(["d-favori-non-lu", "b-non-lu"]);
  });

  it("dans « Canaux », le Général de l'équipe d'abord, puis les autres par nom (#766)", () => {
    const liste = [channel("zeta"), channel("Général", { unread: true }), channel("alpha")];
    const canaux = (unreadFirst: { held: Record<string, boolean> } | null) =>
      buildSections(liste, TEAM, [], ORDER, [], unreadFirst)
        .find((s) => s.id === "channels")
        ?.items.map((c) => c.name);
    expect(canaux(null)).toEqual(["Général", "alpha", "zeta"]);
    // Lu, il revient en tête de « Canaux » ; non lu, il est dans « Non lus ».
    expect(canaux({ held: {} })).toEqual(["alpha", "zeta"]);
  });
});

describe("tri au choix par section (#743)", () => {
  const liste = [
    channel("zeta", { order: 1 }),
    channel("alpha", { order: 3 }),
    channel("mu", { order: 2 }),
    channel("dm-b", { kind: "dm", peer: "@b:exemple.fr", order: 1 }),
    channel("dm-a", { kind: "dm", peer: "@a:exemple.fr", order: 2 }),
  ];
  const ordre = (sorts: Record<string, "name" | "recent">) =>
    Object.fromEntries(
      buildSections(liste, TEAM, [], ORDER, [], null, sorts).map((s) => [s.id, s.items.map((c) => c.id)]),
    );

  it("par défaut : les canaux par nom, les messages directs par activité", () => {
    expect(ordre({})).toMatchObject({ channels: ["alpha", "mu", "zeta"], dms: ["dm-b", "dm-a"] });
  });

  it("au choix : les canaux par activité, les messages directs par nom", () => {
    expect(ordre({ channels: "recent", dms: "name" })).toMatchObject({
      channels: ["zeta", "mu", "alpha"],
      dms: ["dm-a", "dm-b"],
    });
  });

  it("chaque section a son menu de tri, sauf « Non lus » et les Invitations", () => {
    const sections = buildSections([...liste, channel("fav", { favourite: true })], TEAM, [], ORDER, [], null);
    expect(sections.filter((s) => s.sortable).map((s) => s.id)).toEqual(["fav", "channels", "dms"]);
  });
});

describe("glisser un canal sur une section (#743)", () => {
  const perso = [{ id: "perso", name: "Projets", spaceId: TEAM }];
  const canal = channel("canal");
  const direct = channel("direct", { kind: "dm", peer: "@a:exemple.fr" });
  const range = channel("range", { section: "perso" });
  const drop = (id: string, c: Channel, custom = false) => dropPlacement({ id, custom }, c, perso);

  it("Favoris, Basse priorité et les sections personnelles prennent tout canal", () => {
    expect(drop("fav", canal)).toBe("fav");
    expect(drop("low", direct)).toBe("low");
    expect(drop("perso", canal, true)).toBe("perso");
  });

  it("Canaux ne prend que les canaux, Messages directs que les conversations", () => {
    expect(drop("channels", range)).toBe("none");
    expect(drop("channels", direct)).toBeNull();
    expect(drop("dms", channel("direct-range", { kind: "dm", favourite: true }))).toBe("none");
    expect(drop("dms", canal)).toBeNull();
  });

  it("ni Invitations, ni Non lus, ni la section où il est déjà ; pas une invitation", () => {
    expect(drop("invites", canal)).toBeNull();
    expect(drop("unread", canal)).toBeNull();
    expect(drop("channels", canal)).toBeNull();
    expect(drop("perso", range, true)).toBeNull();
    expect(drop("fav", channel("invite", { invited: true }))).toBeNull();
  });
});

describe("zones de dépôt pendant un glisser (#870)", () => {
  const ids = (channels: Channel[], dragged: Channel, unreadFirst: { held: Record<string, HeldPlace> } | null = null) =>
    withDropZones(buildSections(channels, TEAM, [], ORDER, [], unreadFirst), dragged, []).map((s) => (s.zone ? `+${s.id}` : s.id));

  it("Favoris et Basse priorité vides se montrent à leur place ; non vides, elles ne se doublent pas", () => {
    const a = channel("a");
    expect(ids([a], a)).toEqual(["+fav", "channels", "dms", "+low"]);
    expect(ids([a, channel("f", { favourite: true })], a)).toEqual(["fav", "channels", "dms", "+low"]);
    expect(ids([a, channel("l", { lowPriority: true })], a)).toEqual(["+fav", "channels", "dms", "low"]);
    // Après Invitations et Non lus, comme quand elle est pleine.
    const invite = channel("i", { invited: true });
    expect(ids([a, invite, channel("n", { unread: true })], a, { held: {} })).toEqual(["invites", "unread", "+fav", "channels", "dms", "+low"]);
  });

  it("une section qui ne prend pas le canal ne s'ouvre pas", () => {
    // Favori non lu, rangé dans « Non lus » : Favoris est vide, mais il y est déjà.
    const f = channel("f", { favourite: true, unread: true });
    expect(ids([f], f, { held: {} })).toEqual(["unread", "channels", "dms", "+low"]);
  });
});

describe("invitations à une équipe (#1080)", () => {
  it("ouvrent la section « Invitations » en tête, sans doubler celle des canaux", () => {
    const ids = (channels: Channel[], teams: number) =>
      withTeamInvites(buildSections(channels, TEAM, [], ORDER, [], null), teams).map((s) => s.id);
    expect(ids([channel("a")], 1)).toEqual(["invites", "channels", "dms"]);
    expect(ids([channel("a"), channel("i", { invited: true })], 1)).toEqual(["invites", "channels", "dms"]);
    expect(ids([channel("a")], 0)).toEqual(["channels", "dms"]);
  });
});

describe("conversation masquée de la liste (#1825)", () => {
  const dm = (id: string, over: Partial<Channel> = {}) => channel(id, { kind: "dm", teamIds: [], ...over });
  it("n’est dans aucune section, pas même « Non lus »", () => {
    const liste = [dm("visible"), dm("masquee", { hidden: true })];
    for (const unreadFirst of [null, { held: {} }])
      expect(buildSections(liste, TEAM, [], ORDER, [], unreadFirst).flatMap((s) => s.items.map((c) => c.id))).toEqual(["visible"]);
  });

  it("se propose pour une conversation privée, ni en favori, ni non lue, ni en invitation", () => {
    expect(canHide(dm("a"))).toBe(true);
    expect(canHide(channel("g", { kind: "group" }))).toBe(true);
    expect(canHide(channel("canal"))).toBe(false);
    for (const over of [{ favourite: true }, { unread: true }, { mentions: 1 }, { invited: true }])
      expect(canHide(dm("b", over)), JSON.stringify(over)).toBe(false);
  });
});
