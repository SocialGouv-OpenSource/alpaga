// Réactions rapides et nom des réactions pour le lecteur d’écran (#299) ; qui a réagi (#300).

import { describe, expect, it } from "vitest";
import { DEFAULT_REACTIONS, quickReactions, reactionLabel, reactors, reactorsText, sameReaction } from "./reactions";
import type { Reaction } from "./types";

describe("quickReactions", () => {
  it("sans emoji récent : celles de tous les jours", () => {
    expect(quickReactions(3, [])).toEqual(["👍", "❤️", "😂"]);
    expect(quickReactions(6, [])).toEqual(DEFAULT_REACTIONS);
  });

  it("les récentes d’abord, sans doublon, même sans sélecteur de variante", () => {
    expect(quickReactions(3, ["🦄", "👍"])).toEqual(["🦄", "👍", "❤️"]);
    expect(quickReactions(3, ["❤", "🚀"])).toEqual(["❤", "🚀", "👍"]);
    expect(quickReactions(6, ["🦄", "🚀", "🎉", "👀", "✅", "🙏", "👍"])).toEqual(["🦄", "🚀", "🎉", "👀", "✅", "🙏"]);
  });

  it("❤ et ❤️ sont la même réaction", () => {
    expect(sameReaction("❤", "❤️")).toBe(true);
    expect(sameReaction("👍", "👎")).toBe(false);
  });
});

describe("reactionLabel", () => {
  it("l’emoji, le nombre, et « vous » pour sa propre réaction", () => {
    expect(reactionLabel("👍", 1, false)).toBe("👍\u00a0: 1 personne");
    expect(reactionLabel("👍", 3, false)).toBe("👍\u00a0: 3 personnes");
    expect(reactionLabel("👍", 1, true)).toBe("👍\u00a0: vous");
    expect(reactionLabel("👍", 2, true)).toBe("👍\u00a0: vous et 1 autre personne");
    expect(reactionLabel("👍", 4, true)).toBe("👍\u00a0: vous et 3 autres personnes");
  });
});

describe("qui a réagi (#300)", () => {
  const ME = "@vous:exemple.org";
  const person = (name: string) => ({ userId: `@${name.toLowerCase().replace(/\W/g, "")}:exemple.org`, name });
  const marie = person("Marie Lefèvre");
  const karim = person("Karim Benali");
  const vous = { userId: ME, name: "Vous Même" };
  const reaction = (over: Partial<Reaction>): Reaction => ({ key: "👍", count: 1, mine: false, senders: [], ...over });

  it("une personne, plusieurs, dans l’ordre de leurs réactions", () => {
    expect(reactorsText(reaction({ senders: [marie] }), ME)).toBe("Marie Lefèvre a réagi avec 👍");
    expect(reactorsText(reaction({ count: 2, senders: [karim, marie] }), ME)).toBe(
      "Karim Benali et Marie Lefèvre ont réagi avec 👍",
    );
  });

  it("« vous » après les autres, et le verbe qui va avec", () => {
    expect(reactorsText(reaction({ mine: true, senders: [vous] }), ME)).toBe("Vous avez réagi avec 👍");
    expect(reactorsText(reaction({ count: 3, mine: true, senders: [vous, marie, karim] }), ME)).toBe(
      "Marie Lefèvre, Karim Benali et vous avez réagi avec 👍",
    );
  });

  it("dix noms au plus, puis « vous », puis « et N autres » (relecture de DESIGN)", () => {
    const named = (n: number) => Array.from({ length: n }, (_, i) => person(`Personne ${i + 1}`));
    const dix = named(10)
      .map((p) => p.name)
      .join(", ");
    expect(reactorsText(reaction({ count: 10, senders: named(10) }), ME)).toBe(
      `${dix.replace(/, Personne 10$/, " et Personne 10")} ont réagi avec 👍`,
    );
    expect(reactorsText(reaction({ count: 11, senders: named(11) }), ME)).toBe(`${dix} et 1\u00a0autre ont réagi avec 👍`);
    // Les 50 que nomme le moteur, et 12 de plus : 10 noms, puis 40 + 12 autres.
    expect(reactorsText(reaction({ count: 62, senders: named(50) }), ME)).toBe(`${dix} et 52\u00a0autres ont réagi avec 👍`);
    // « vous » reste, après les dix noms.
    expect(reactorsText(reaction({ count: 62, mine: true, senders: named(50) }), ME)).toBe(
      `${dix}, vous et 51\u00a0autres avez réagi avec 👍`,
    );
  });

  it("au-delà des 50 que le moteur nomme, vous êtes compté", () => {
    const named = Array.from({ length: 50 }, (_, i) => person(`Personne ${i + 1}`));
    // Votre réaction est venue après les 50 premières : vous êtes compté, pas nommé deux fois.
    expect(reactors(reaction({ count: 62, mine: true, senders: named }), ME)).toEqual({
      others: named,
      mine: true,
      unnamed: 11,
    });
    expect(reactorsText(reaction({ count: 2, mine: true, senders: [marie] }), ME)).toBe(
      "Marie Lefèvre et vous avez réagi avec 👍",
    );
  });

  it("sans nom du moteur : le nombre de personnes", () => {
    expect(reactorsText(reaction({ count: 3 }), ME)).toBe("3\u00a0personnes ont réagi avec 👍");
    expect(reactorsText(reaction({ count: 1 }), ME)).toBe("1\u00a0personne a réagi avec 👍");
    expect(reactorsText(reaction({ count: 3, mine: true }), ME)).toBe("Vous et 2\u00a0autres avez réagi avec 👍");
  });

  it("noms de droite à gauche ou piégés : isolés, sans contrôles (#379)", () => {
    const salma = { ...person("سلمى"), userId: "@salma:exemple.fr" };
    const piege = { ...person("\u202Eeiluj\u2069"), userId: "@piege:exemple.fr" };
    const vide = { ...person("\u200F\u2067"), userId: "@vide:exemple.fr" };
    // L’arabe garde ses lettres, isolé : « et vous » reste à sa place.
    expect(reactorsText(reaction({ count: 2, mine: true, senders: [salma] }), ME)).toBe(
      "\u2068سلمى\u2069 et vous avez réagi avec 👍",
    );
    // Le forçage de droite à gauche et le U+2069 caché sont retirés : le reste ne bouge pas.
    expect(reactorsText(reaction({ count: 2, senders: [piege, marie] }), ME)).toBe(
      "Eiluj et Marie Lefèvre ont réagi avec 👍",
    );
    // Fait seulement de contrôles : l’identifiant.
    expect(reactorsText(reaction({ senders: [vide] }), ME)).toBe("@vide:exemple.fr a réagi avec 👍");
  });

  it("sans session, personne n’est « vous »", () => {
    expect(reactorsText(reaction({ count: 2, senders: [vous, marie] }), null)).toBe(
      "Vous Même et Marie Lefèvre ont réagi avec 👍",
    );
  });
});
