// Commandes « / » (#742) : ce que veut dire un texte envoyé, et la liste proposée à la frappe.

import { describe, expect, it } from "vitest";
import { commandOptions, commandQuery, dayStart, parseCommand, parseDay } from "./commands";

describe("parseCommand", () => {
  it("une commande connue, avec ce qui la suit", () => {
    const parsed = parseCommand("/me arrive dans 5 minutes ");
    expect(parsed.kind === "command" && [parsed.command.name, parsed.arg]).toEqual(["me", "arrive dans 5 minutes"]);
    const msg = parseCommand("/MSG @marie:exemple.fr bonjour\nà demain");
    expect(msg.kind === "command" && [msg.command.name, msg.arg]).toEqual(["msg", "@marie:exemple.fr bonjour\nà demain"]);
    const leave = parseCommand("/leave");
    expect(leave.kind === "command" && [leave.command.name, leave.arg]).toEqual(["leave", ""]);
  });

  it("une commande inconnue ne part pas comme texte", () => {
    expect(parseCommand("/away")).toEqual({ kind: "unknown", name: "away" });
    expect(parseCommand("/statut en réunion")).toEqual({ kind: "unknown", name: "statut" });
  });

  it("« // » envoie le texte avec un seul « / »", () => {
    expect(parseCommand("//me reste du texte")).toEqual({ kind: "text", text: "/me reste du texte" });
  });

  it("un chemin, un « / » seul ou un « // » de code restent du texte", () => {
    for (const text of ["/home/moi/notes.txt", "/", "/ bonjour", "// commentaire", "bonjour /me"])
      expect(parseCommand(text)).toEqual({ kind: "text", text });
  });
});

describe("liste à la frappe de « / »", () => {
  it("s'ouvre tant que le curseur est dans le premier mot", () => {
    expect(commandQuery("/", 1)).toBe("");
    expect(commandQuery("/In", 3)).toBe("in");
    expect(commandQuery("/me ", 4)).toBeNull();
    expect(commandQuery("/me arrive", 2)).toBeNull();
    expect(commandQuery("bonjour /me", 11)).toBeNull();
    expect(commandQuery("/home/moi", 5)).toBeNull();
  });

  it("filtre par le début du nom", () => {
    expect(commandOptions("").length).toBe(11);
    expect(commandOptions("m").map((c) => c.name)).toEqual(["me", "msg", "mute"]);
    expect(commandOptions("x")).toEqual([]);
  });
});


describe("/date : le jour demandé (#968)", () => {
  // Mardi 22 décembre 2026, 10 h 15, heure de l'ordinateur.
  const now = new Date(2026, 11, 22, 10, 15).getTime();
  const day = (y: number, m: number, d: number) => new Date(y, m - 1, d).getTime();

  it("aujourd'hui et hier, à minuit", () => {
    expect(parseDay("aujourd’hui", now)).toBe(day(2026, 12, 22));
    expect(parseDay(" Aujourd'hui ", now)).toBe(day(2026, 12, 22));
    expect(parseDay("hier", now)).toBe(day(2026, 12, 21));
    expect(dayStart(now)).toBe(day(2026, 12, 22));
  });

  it("JJ/MM, avec ou sans année", () => {
    expect(parseDay("14/12/2026", now)).toBe(day(2026, 12, 14));
    expect(parseDay("14/12/26", now)).toBe(day(2026, 12, 14));
    expect(parseDay("1.3", now)).toBe(day(2026, 3, 1));
    // Sans année, un jour encore à venir est celui de l'an dernier.
    expect(parseDay("25/12", now)).toBe(day(2025, 12, 25));
  });

  it("ni date impossible, ni jour à venir, ni texte", () => {
    expect(parseDay("31/02/2026", now)).toBeNull();
    expect(parseDay("25/12/2026", now)).toBeNull();
    expect(parseDay("lundi", now)).toBeNull();
    expect(parseDay("", now)).toBeNull();
  });
});
