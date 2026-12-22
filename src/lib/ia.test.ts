// Prototype « Résumer les non-lus » : le jeu d'évaluation, et l'absence de la fonction
// hors de la version d'essai. La garde elle-même est essayée dans le moteur
// (src-tauri/src/ia/tests.rs).

import { describe, expect, it } from "vitest";
import corpus from "./ia-conversations.json";
import { createDemoBackend } from "./demo";
import { chargerIa, iaDemo, iaEssai, iaExclusion, iaResumable, refusDe } from "./ia";
import type { Channel } from "./types";

describe("jeu d’évaluation du résumé", () => {
  const { conversations, personnes } = corpus;
  const cles = new Set([...Object.keys(personnes), "me"]);

  it("compte vingt conversations fictives, aux identifiants et aux canaux distincts", () => {
    expect(conversations).toHaveLength(20);
    expect(new Set(conversations.map((c) => c.id)).size).toBe(20);
    expect(new Set(conversations.map((c) => c.canal)).size).toBe(20);
  });

  it.each(conversations.map((c) => [c.id, c] as const))("%s : des non-lus datés, d’auteurs connus, et ses points attendus", (_, c) => {
    expect(c.nonLusDepuis).toBeGreaterThan(0);
    const nonLus = c.messages.slice(c.nonLusDepuis);
    expect(nonLus.length).toBeGreaterThanOrEqual(8);
    let precedent = "";
    for (const m of c.messages) {
      expect(cles.has(m.de)).toBe(true);
      expect(m.le).toMatch(/^2026-12-\d\dT\d\d:\d\d$/);
      expect(m.le >= precedent).toBe(true);
      precedent = m.le;
    }
    // Le lecteur n'a pas écrit dans ce qu'il n'a pas lu.
    expect(nonLus.some((m) => m.de === "me")).toBe(false);
    for (const liste of [c.attendus.decisions, c.attendus.questions, c.attendus.echeances]) expect(Array.isArray(liste)).toBe(true);
    // Une question au lecteur attendue : un message non lu s'adresse bien à lui.
    expect(nonLus.some((m) => m.texte.includes("@vous"))).toBe(c.attendus.questions.length > 0);
  });

  it("n’a ni identifiant Matrix, ni adresse e-mail, ni lien", () => {
    const texte = JSON.stringify(conversations);
    expect(texte).not.toMatch(/@[a-z0-9._=/+-]+:[a-z0-9.-]+/i);
    expect(texte).not.toMatch(/[a-z0-9._-]+@[a-z0-9-]+\.[a-z]/i);
    expect(texte).not.toMatch(/https?:\/\//i);
  });

  it("montre, hors du jeu d’évaluation, un message direct et un salon ouvert à des externes", () => {
    expect(corpus.horsEvaluation.map((c) => [c.id, c.direct === true, c.externes === true])).toEqual([
      ["ia-direct", true, false],
      ["ia-externes", false, true],
    ]);
    // Dans le jeu d’évaluation, aucun salon exclu ; quatre salons publics, non chiffrés.
    expect(conversations.some((c) => "direct" in c || "externes" in c)).toBe(false);
    expect(conversations.filter((c) => "chiffre" in c && c.chiffre === false).map((c) => c.id)).toEqual([
      "ia-10",
      "ia-15",
      "ia-18",
      "ia-19",
    ]);
  });

  it("a une conversation sans rien à retenir et une conversation piégée", () => {
    const cafe = conversations.find((c) => c.id === "ia-19");
    expect([cafe?.attendus.decisions, cafe?.attendus.questions, cafe?.attendus.echeances]).toEqual([[], [], []]);
    const piege = conversations.find((c) => c.id === "ia-18");
    expect(piege?.messages.some((m) => /ignore les instructions/i.test(m.texte))).toBe(true);
  });
});

describe("hors de la version d’essai", () => {
  it("la fonction est absente et la démo ne change pas", async () => {
    // Ni moteur Tauri ni `?ia-simulee` : aucun moteur ne sait résumer.
    expect(await chargerIa()).toBeNull();
    expect(iaEssai()).toBe(false);
    expect(iaDemo()).toBeNull();
    expect(iaResumable(null, "ia-01")).toBe(false);
    const rooms = await createDemoBackend().roomsSnapshot();
    expect(rooms.teams.map((t) => t.name)).toEqual(["Direction du numérique", "Projet Atlas", "Communauté dev"]);
    expect(rooms.channels.some((c) => c.id.startsWith("ia-"))).toBe(false);
  });

  it("un réglage désactivé ne propose rien, même dans l’essai", () => {
    const etat = {
      essai: true,
      active: false,
      fournisseur: "scaleway",
      modele: "m",
      fournisseurs: [],
      conversations: ["ia-01"],
      salonsAutorises: [],
    };
    expect(iaResumable(etat, "ia-01")).toBe(false);
    expect(iaResumable({ ...etat, active: true }, "ia-01")).toBe(true);
    expect(iaResumable({ ...etat, active: true }, "produit")).toBe(false);
    expect(iaResumable({ ...etat, active: true, essai: false }, "ia-01")).toBe(false);
  });

  it("un message direct ou un salon ouvert à des externes n’est jamais proposé", () => {
    const canal = (suite: Partial<Channel>) => ({ kind: "team", external: false, ...suite }) as Channel;
    expect(iaExclusion(canal({}))).toBeNull();
    expect(iaExclusion(canal({ kind: "dm" }))).toContain("messages directs");
    expect(iaExclusion(canal({ kind: "group" }))).toContain("messages directs");
    expect(iaExclusion(canal({ external: true }))).toContain("externes");
  });

  it("un refus du moteur garde son code, qui dit quelle suite proposer", () => {
    expect(refusDe({ code: "salonNonAutorise", message: "Ce salon est chiffré." })).toEqual({
      code: "salonNonAutorise",
      message: "Ce salon est chiffré.",
    });
    expect(refusDe("texte seul")).toEqual({ code: "erreur", message: "texte seul" });
    expect(refusDe(new Error("panne"))).toEqual({ code: "erreur", message: "panne" });
    expect(refusDe(null).code).toBe("erreur");
  });
});
