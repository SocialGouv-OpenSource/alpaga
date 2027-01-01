// Recherches de personnes (#1582) : l’ordre, les doublons, et la liste qui ne bouge pas.

import { describe, expect, it } from "vitest";
import { directPeople, keepShown, knownPeople, namedAfter, restOfDirectory, stillFound, type KnownPerson } from "./people";
import type { Channel, Person } from "./types";

const person = (id: string, name: string): KnownPerson => ({
  userId: `@${id}:exemple.fr`,
  name,
  avatar: null,
  email: null,
  external: false,
});
const names = (people: Person[]) => people.map((p) => p.name);
const all = () => true;

const alice = person("alice.martin", "Alice Martin [Exemple]");
const bruno = person("bruno.petit", "Bruno Petit [Exemple]");
const chloe = person("chloe.martin", "Chloé Martin [Exemple]");
const denis = person("denis.martin", "Denis Martin [Exemple]");

describe("personnes connues", () => {
  it("les conversations privées d’abord, dans leur ordre, puis l’équipe, sans doublon", () => {
    const sources = { directs: [denis, alice], team: [alice, bruno, chloe, denis], accepts: all };
    expect(knownPeople(sources, "")).toEqual([denis, alice, bruno, chloe]);
    expect(knownPeople(sources, "martin")).toEqual([denis, alice, chloe]);
    // Sans tenir compte des accents ni de l’ordre des mots.
    expect(knownPeople(sources, "martin chloe")).toEqual([chloe]);
  });

  it("deux homonymes restent deux personnes", () => {
    const other = person("alice.martin2", "Alice Martin [Autre]");
    expect(knownPeople({ directs: [], team: [alice, other], accepts: all }, "alice")).toEqual([alice, other]);
  });

  it("une personne écartée n’est pas proposée", () => {
    const accepts = (p: Person) => p.userId !== alice.userId;
    expect(knownPeople({ directs: [alice], team: [alice, chloe], accepts }, "martin")).toEqual([chloe]);
  });

  it("une conversation privée donne sa personne ; une invitation, un groupe ou un canal, non", () => {
    const channel = (c: Partial<Channel>) => ({ kind: "dm", invited: false, avatar: null, name: "Alice Martin", ...c }) as Channel;
    const found = directPeople(
      [
        channel({ peer: "@alice:exemple.fr" }),
        channel({ peer: "@bruno:exemple.fr", invited: true }),
        channel({ peer: null }),
        channel({ peer: "@denis:exemple.fr", kind: "group" }),
        channel({ peer: "@eve:externe.exemple.fr" }),
      ],
      (id) => id.includes("externe"),
    );
    expect(found.map((p) => [p.userId, p.external])).toEqual([
      ["@alice:exemple.fr", false],
      ["@eve:externe.exemple.fr", true],
    ]);
  });
});

describe("liste affichée", () => {
  it("ce qui arrive ensuite s’ajoute dessous, sans déplacer ni répéter personne", () => {
    expect(keepShown([denis], [alice, bruno, denis], 20)).toEqual([denis, alice, bruno]);
    expect(names(keepShown([denis], [alice, bruno], 2))).toEqual(names([denis, alice]));
  });

  it("de la réponse précédente restent ceux qui correspondent encore, dans leur ordre", () => {
    const mail: Person = { ...denis, email: "denis.martin@exemple.fr" };
    expect(stillFound([denis, alice, bruno, mail], "marti")).toEqual([denis, alice]);
    // Une adresse ou un identifiant donne une personne à chaque frappe : rien n’est gardé.
    expect(stillFound([denis], "@denis.martin")).toEqual([]);
  });

  it("l’annuaire garde son ordre, sans les personnes connues déjà affichées", () => {
    const mail: Person = { userId: null, name: "contact@exemple.fr", avatar: null, email: "contact@exemple.fr", external: true };
    expect(restOfDirectory([chloe, alice, mail, bruno, bruno], [alice])).toEqual([chloe, mail, bruno]);
  });
});

describe("namedAfter (#1777)", () => {
  it("les prénoms, le nôtre en dernier ; au-delà de quatre, les autres sont comptés", () => {
    expect(namedAfter(["Camille Roux", "Jean-Luc Petit"], "Alex Morel")).toBe("Camille, Jean-Luc et Alex");
    expect(namedAfter(["Ana A", "Bob B", "Cléo C"], "Alex Morel")).toBe("Ana, Bob, Cléo et Alex");
    expect(namedAfter(["Ana A", "Bob B", "Cléo C", "Dan D"], "Alex Morel")).toBe("Ana, Bob, Cléo et 2 autres");
  });

  it("une adresse ou un identifiant ne s’y écrit pas ; un nom vide ne laisse pas de trou", () => {
    expect(namedAfter(["marie.durand@exemple.fr", "@paul:exemple.fr", " "], "")).toBe("Marie et Paul");
  });
});
