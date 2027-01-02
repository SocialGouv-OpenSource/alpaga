// @vitest-environment jsdom
//
// Canaux proposés après « # » (#1812) : deux canaux du même nom, que la démo n'a pas.
// Données fictives uniquement.

import { describe, expect, it, vi } from "vitest";
import { distinctLabel, withMentions } from "../lib/mentions";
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

  it("deux canaux du même nom et de la même équipe se distinguent, et gardent chacun leur lien (#1910)", () => {
    const jumeau = (id: string, memberCount: number, topic: string, order: number, teamIds = ["!a:exemple.fr"]) =>
      ({ ...canal(id, "projet", teamIds), memberCount, topic, order }) as Channel;
    const details = (canaux: Channel[]) =>
      Object.fromEntries(channelOptions("proj", canaux, EQUIPES, "!a:exemple.fr").map((o) => [o.channel.id, o.detail.replace(/\u00a0/g, " ")]));
    expect(details([jumeau("!x", 12, "Suivi du projet", 2), jumeau("!y", 1, "", 1), jumeau("!z", 1, "", 3, ["!b:exemple.fr"])])).toEqual({
      "!x": "12 membres · Suivi du projet",
      "!y": "1 membre",
      "!z": "",
    });
    // Un doublon fraîchement créé a les mêmes membres et le même objet.
    const doublons = [jumeau("!x:exemple.fr", 1, "Suivi", 2), jumeau("!y:exemple.fr", 1, "Suivi", 1)];
    expect(details(doublons)).toEqual({
      "!x:exemple.fr": "1 membre · n° 2 par activité récente · Suivi",
      "!y:exemple.fr": "1 membre · n° 1 par activité récente · Suivi",
    });

    const refs: { label: string; href: string }[] = [];
    let text = "";
    for (const { channel, label } of channelOptions("proj", doublons, EQUIPES, "!a:exemple.fr")) {
      const href = `https://matrix.to/#/${channel.id}`;
      const inserted = distinctLabel(label, href, text, refs);
      refs.push({ label: inserted, href });
      text += `${inserted} `;
    }
    const links = [...withMentions(text, refs).markdown.matchAll(/<([^>]+)>/g)].map((m) => m[1]);
    expect(new Set(links)).toEqual(new Set(doublons.map((c) => `https://matrix.to/#/${c.id}`)));
  });
});
