// Les notes de la mise à jour proposée (#1340) : le choix des versions dans le texte de
// `latest.json`, qui n'est pas signé.
import { describe, expect, it } from "vitest";
import { notesOf, releaseNotes } from "./releaseNotes";

const NOTES = `## 0.4.29 — 3 janvier 2027

- **Canaux.** Trois.

## 0.4.28 — 2 janvier 2027 (non publiée)

- Ses nouveautés sont dans la 0.4.29.

## 0.4.27 — 1 janvier 2027

Une phrase.

- **Messages.** Deux.

## 0.4.26 — 23 décembre 2026

- Déjà installée.

## 0.4.9 — 20 décembre 2026

- Plus ancienne encore.`;

const versions = (notes: string | null, current: string, offered: string) =>
  releaseNotes(notes, current, offered).map((n) => n.version);

describe("releaseNotes", () => {
  it("garde toutes les versions sautées, la plus récente en tête, chacune avec sa date et son texte", () => {
    expect(releaseNotes(NOTES, "0.4.26", "0.4.29")).toEqual([
      { version: "0.4.29", date: "3 janvier 2027", body: "- **Canaux.** Trois." },
      { version: "0.4.27", date: "1 janvier 2027", body: "Une phrase.\n\n- **Messages.** Deux." },
    ]);
  });

  it("compare les numéros comme des nombres, et s'arrête à la version proposée", () => {
    expect(versions(NOTES, "0.4.9", "0.4.27")).toEqual(["0.4.27", "0.4.26"]);
    expect(versions(NOTES, "0.4.26-beta.1", "0.4.29")).toEqual(["0.4.29", "0.4.27"]);
    // L'ordre du texte ne compte pas.
    const inverse = "## 0.4.27 — 1 janvier 2027\n\nUn.\n\n## 0.4.29 — 3 janvier 2027\n\nDeux.";
    expect(versions(inverse, "0.4.26", "0.4.29")).toEqual(["0.4.29", "0.4.27"]);
  });

  it("lit des fins de ligne de Windows, et une version écrite deux fois une seule fois", () => {
    const twice = "## 0.5.0 — 3 janvier 2027\r\n\r\nUn.\r\n\r\n## 0.5.0 — 3 janvier 2027\r\n\r\nDeux.";
    expect(releaseNotes(twice, "0.4.26", "0.5.0")).toEqual([
      { version: "0.5.0", date: "3 janvier 2027", body: "Un." },
    ]);
  });

  it("ne rend rien sans section pour la version proposée : les autres passeraient pour ses notes", () => {
    expect(releaseNotes(NOTES, "0.4.26", "0.4.30")).toEqual([]);
    expect(releaseNotes(NOTES, "0.4.26", "0.4.28")).toEqual([]);
  });

  it("ne rend rien sans texte utilisable", () => {
    for (const notes of [null, "", "Version 0.5.0 d’Alpaga.", "## À venir\n\n- Bientôt.", "## 0.5.0 — 3 janvier 2027\n\n"]) {
      expect(releaseNotes(notes, "0.4.26", "0.5.0")).toEqual([]);
    }
    const huge = `## 0.5.0 — 3 janvier 2027\n\n${"a".repeat(60_000)}`;
    expect(releaseNotes(huge, "0.4.26", "0.5.0")).toEqual([]);
    // Une version déjà installée n'a rien de neuf à dire.
    expect(releaseNotes(NOTES, "0.4.29", "0.4.29")).toEqual([]);
  });

  it("n'attend des notes que d'une mise à jour proposée", () => {
    expect(notesOf({ kind: "idle" })).toEqual([]);
    expect(notesOf({ kind: "failed", message: "x", version: "9.9.0" })).toEqual([]);
    expect(notesOf({ kind: "available", version: "99.0.0", notes: "## 99.0.0 — demain\n\nUn." })).toHaveLength(1);
  });
});
