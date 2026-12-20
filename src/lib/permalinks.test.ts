import { describe, expect, it } from "vitest";
import { messagePermalink, parsePermalink } from "./permalinks";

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
