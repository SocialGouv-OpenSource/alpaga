// Commandes « / » (#742) : ce que veut dire un texte envoyé, et la liste proposée à la frappe.

import { describe, expect, it } from "vitest";
import { commandOptions, commandQuery, parseCommand } from "./commands";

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
    expect(commandOptions("").length).toBe(10);
    expect(commandOptions("m").map((c) => c.name)).toEqual(["me", "msg", "mute"]);
    expect(commandOptions("x")).toEqual([]);
  });
});

