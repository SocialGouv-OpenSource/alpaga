// Vue « Brouillons » (#662) : les messages commencés et pas envoyés, du plus récent au plus ancien.

import { describe, expect, it } from "vitest";
import { draftList, type State } from "./store";

const state = {
  drafts: {
    "!a:exemple.fr": "Compte rendu à finir",
    "!b:exemple.fr|$racine": "Réponse dans le fil",
    "!c:exemple.fr": "   ",
    "!quitte:exemple.fr": "Canal quitté",
    "!invite:exemple.fr": "Pas encore rejoint",
  },
  draftTimes: { "!a:exemple.fr": 100, "!b:exemple.fr|$racine": 200 },
  channels: [
    { id: "!a:exemple.fr", invited: false },
    { id: "!b:exemple.fr", invited: false },
    { id: "!c:exemple.fr", invited: false },
    { id: "!invite:exemple.fr", invited: true },
  ],
} as unknown as State;

describe("vue « Brouillons » (#662)", () => {
  it("les brouillons non vides des canaux rejoints, fils compris, du plus récent au plus ancien", () => {
    expect(draftList(state)).toEqual([
      { key: "!b:exemple.fr|$racine", roomId: "!b:exemple.fr", threadRoot: "$racine", text: "Réponse dans le fil", at: 200 },
      { key: "!a:exemple.fr", roomId: "!a:exemple.fr", threadRoot: null, text: "Compte rendu à finir", at: 100 },
    ]);
  });
});
