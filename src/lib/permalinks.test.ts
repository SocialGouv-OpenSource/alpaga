import { describe, expect, it } from "vitest";
import { messagePermalink, parsePermalink, permalinkServers, roomPermalink, roomServers } from "./permalinks";
import type { Channel } from "./types";

describe("parsePermalink", () => {
  it("lit un salon, une adresse de salon et une personne", () => {
    expect(parsePermalink("https://matrix.to/#/!abc:exemple.fr?via=exemple.fr")).toEqual({
      kind: "room",
      id: "!abc:exemple.fr",
    });
    expect(parsePermalink("https://tchap.gouv.fr/#/room/%23equipe:exemple.fr")).toEqual({
      kind: "room",
      id: "#equipe:exemple.fr",
    });
    expect(parsePermalink("https://matrix.to/#/@jeanne:exemple.fr")).toEqual({ kind: "user", id: "@jeanne:exemple.fr" });
  });

  // Aller au message (#614) : le lien d'un message garde son identifiant.
  it("lit le message d'un lien vers un message, de Tchap ou de matrix.to", () => {
    expect(parsePermalink("https://matrix.to/#/!abc:exemple.fr/$evt123?via=exemple.fr")).toEqual({
      kind: "room",
      id: "!abc:exemple.fr",
      eventId: "$evt123",
    });
    expect(parsePermalink("https://tchap.gouv.fr/#/room/!abc:exemple.fr/%24evt123")).toEqual({
      kind: "room",
      id: "!abc:exemple.fr",
      eventId: "$evt123",
    });
    // Le lien qu'Alpaga copie pour un message se relit tel quel.
    expect(parsePermalink(messagePermalink("!abc:exemple.fr", "$evt123"))).toEqual({
      kind: "room",
      id: "!abc:exemple.fr",
      eventId: "$evt123",
    });
  });

  it("ne prend pas pour un message ce qui n'en est pas un", () => {
    expect(parsePermalink("https://matrix.to/#/!abc:exemple.fr/autre")).toEqual({ kind: "room", id: "!abc:exemple.fr" });
  });
});

// Lien de partage (#850) : depuis la version 12, l'identifiant d'un salon ne porte plus de serveur.
describe("roomPermalink", () => {
  const V12 = "!31hneApxJ_1o-63DmFrpeqnkFfWppnzWso1JvH3ogLM";
  const channel = (c: Partial<Channel>) => ({ id: V12, aliases: [], peer: null, kind: "team", ...c }) as Channel;

  it("un salon qui porte son serveur garde son lien, quels que soient les autres serveurs", () => {
    for (const servers of [[], ["ailleurs.fr"]]) {
      expect(roomPermalink("!abc:exemple.fr", servers)).toBe("https://matrix.to/#/!abc:exemple.fr?via=exemple.fr");
      expect(messagePermalink("!abc:agent.tchap.gouv.fr", "$evt", servers)).toBe(
        "https://tchap.gouv.fr/#/room/!abc:agent.tchap.gouv.fr/$evt?via=agent.tchap.gouv.fr",
      );
    }
  });

  it("un salon de version 12 : les serveurs de son adresse et de ses membres, jamais son identifiant", () => {
    const servers = roomServers(channel({ aliases: ["#equipe:exemple.fr", "#autre:exemple.org"] }), "@moi:agent.exemple.fr");
    expect(servers).toEqual(["exemple.fr", "agent.exemple.fr"]);
    expect(roomPermalink(V12, servers)).toBe(`https://matrix.to/#/${V12}?via=exemple.fr&via=agent.exemple.fr`);
    expect(messagePermalink(V12, "$evt", servers)).toBe(
      `https://matrix.to/#/${V12}/$evt?via=exemple.fr&via=agent.exemple.fr`,
    );
    // Conversation à deux : l'autre personne aussi, chaque serveur une seule fois.
    expect(roomServers(channel({ peer: "@elle:exemple.org" }), "@moi:exemple.fr")).toEqual(["exemple.fr", "exemple.org"]);
    expect(roomServers(channel({ peer: "@elle:exemple.fr" }), "@moi:exemple.fr")).toEqual(["exemple.fr"]);
    // Salon Tchap : le lien de Tchap web. Trois serveurs au plus. Aucun serveur connu : pas de `via`.
    expect(roomPermalink(V12, ["agent.tchap.gouv.fr"])).toBe(`https://tchap.gouv.fr/#/room/${V12}?via=agent.tchap.gouv.fr`);
    expect(permalinkServers(roomPermalink(V12, ["a.fr", "b.fr", "c.fr", "d.fr"]))).toEqual(["a.fr", "b.fr", "c.fr"]);
    expect(roomPermalink(V12)).toBe(`https://matrix.to/#/${V12}`);
    expect(messagePermalink(V12, "$evt")).toBe(`https://matrix.to/#/${V12}/$evt`);
  });

  it("le lien d'un salon de version 12 se relit dans Alpaga, avec ses serveurs", () => {
    const servers = ["agent.tchap.gouv.fr", "exemple.fr:8448"];
    expect(parsePermalink(roomPermalink(V12, servers))).toEqual({ kind: "room", id: V12 });
    expect(parsePermalink(messagePermalink(V12, "$evt", servers))).toEqual({ kind: "room", id: V12, eventId: "$evt" });
    expect(parsePermalink(messagePermalink(V12, "$evt"))).toEqual({ kind: "room", id: V12, eventId: "$evt" });
    expect(permalinkServers(roomPermalink(V12, servers))).toEqual(servers);
    expect(permalinkServers(roomPermalink(V12))).toEqual([]);
    // Une personne et une adresse de salon ont toujours un serveur.
    for (const id of ["!", "@jeanne", "%23equipe"]) expect(parsePermalink(`https://matrix.to/#/${id}`)).toBeNull();
  });
});
