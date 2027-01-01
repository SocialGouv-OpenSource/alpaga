// Vue « Brouillons » (#662) : les messages commencés et pas envoyés, du plus récent au plus ancien.

import { describe, expect, it } from "vitest";
import { draftList, getState, type State } from "./store";

const LEA = { userId: "@lea:exemple.fr", name: "Léa Exemple", avatar: null, email: null, external: false };

const state = {
  drafts: {
    "!a:exemple.fr": "Compte rendu à finir",
    "!b:exemple.fr|$racine": "Réponse dans le fil",
    "!c:exemple.fr": "   ",
    "!quitte:exemple.fr": "Canal quitté",
    "!invite:exemple.fr": "Pas encore rejoint",
    "!remplace:exemple.fr": "Commencé avant le remplacement",
    "direct:@lea:exemple.fr": "Bonjour Léa",
  },
  directPeople: { "direct:@lea:exemple.fr": LEA },
  draftTimes: { "!a:exemple.fr": 100, "!b:exemple.fr|$racine": 200 },
  channels: [
    { id: "!a:exemple.fr", invited: false },
    { id: "!b:exemple.fr", invited: false },
    { id: "!c:exemple.fr", invited: false },
    { id: "!invite:exemple.fr", invited: true },
  ],
  replaced: [{ id: "!remplace:exemple.fr", invited: false }],
} as unknown as State;

describe("vue « Brouillons » (#662)", () => {
  it("les brouillons non vides des canaux rejoints, fils compris, du plus récent au plus ancien", () => {
    expect(draftList(state)).toEqual([
      { key: "!b:exemple.fr|$racine", roomId: "!b:exemple.fr", threadRoot: "$racine", text: "Réponse dans le fil", at: 200 },
      { key: "!a:exemple.fr", roomId: "!a:exemple.fr", threadRoot: null, text: "Compte rendu à finir", at: 100 },
      // Canal remplacé depuis (#1139) : son brouillon n’est pas perdu.
      { key: "!remplace:exemple.fr", roomId: "!remplace:exemple.fr", threadRoot: null, text: "Commencé avant le remplacement", at: null },
      // Conversation pas encore créée (#1655) : pas de salon, mais une personne.
      { key: "direct:@lea:exemple.fr", roomId: "", threadRoot: null, person: LEA, text: "Bonjour Léa", at: null },
    ]);
  });

  it("vide au démarrage, avant la première liste des canaux", () => {
    expect(draftList(getState())).toEqual([]);
  });
});
