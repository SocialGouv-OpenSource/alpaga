// @vitest-environment jsdom
//
// Canaux proposés après « # » (#1812) : deux canaux du même nom, que la démo n'a pas.
// Données fictives uniquement.

import { describe, expect, it, vi } from "vitest";
import { withMentions } from "../lib/mentions";
import type { Channel, Team } from "../lib/types";
import { channelOptions } from "./ChannelSuggestions";

vi.hoisted(() => {
  // jsdom ne l’a pas ; le thème la lit dès son chargement.
  window.matchMedia = ((query: string) => ({ matches: false, media: query, addEventListener: () => {} })) as unknown as typeof window.matchMedia;
});

const equipe = (id: string, name: string): Team => ({ id, name, avatar: null, memberCount: 3, canAddChannels: false });
const canal = (id: string, name: string, teamIds: string[]) =>
  ({ id, name, teamIds, kind: "team", peer: null, invited: false, aliases: [] }) as unknown as Channel;

const EQUIPES = [equipe("!a:exemple.fr", "Studio"), equipe("!b:exemple.fr", "Atlas")];
const CANAUX = [
  canal("!un:exemple.fr", "général", ["!a:exemple.fr"]),
  canal("!deux:exemple.fr", "général", ["!b:exemple.fr"]),
  canal("!trois:exemple.fr", "annonces", ["!a:exemple.fr"]),
];
const proposer = (query: string, teamId: string) => channelOptions(query, CANAUX, EQUIPES, teamId);

describe("channelOptions", () => {
  it("dit l’équipe de chaque homonyme, même dans l’équipe ouverte", () => {
    expect(proposer("gen", "!a:exemple.fr").map((o) => [o.label, o.here])).toEqual([
      ["#général (Studio)", true],
      ["#général (Atlas)", false],
    ]);
    expect(proposer("ann", "!b:exemple.fr").map((o) => o.label)).toEqual(["#annonces"]);
  });

  it("deux homonymes choisis en changeant d’équipe gardent chacun leur lien", () => {
    const choix = ["!a:exemple.fr", "!b:exemple.fr"].map((teamId) => {
      const { channel, label } = proposer("gen", teamId)[0];
      return { label, href: `https://matrix.to/#/${channel.id}` };
    });
    const { markdown } = withMentions(choix.map((c) => c.label).join(" et "), choix);
    expect([...markdown.matchAll(/<([^>]+)>/g)].map((m) => m[1])).toEqual([
      "https://matrix.to/#/!un:exemple.fr",
      "https://matrix.to/#/!deux:exemple.fr",
    ]);
  });
});
