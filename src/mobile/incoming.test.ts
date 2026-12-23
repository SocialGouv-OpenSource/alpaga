// Partage reçu d’une autre app (#962) : ce que la page fait d’une description venue d’ailleurs.

import { describe, expect, it } from "vitest";
import { formatMib } from "../lib/uploads";
import { readManifest, sharedName, sharedText, sharedType, shareTitle, usable } from "./incoming";

describe("nom d’un fichier reçu", () => {
  it("un nom ordinaire reste tel quel, accents et espaces compris", () => {
    expect(sharedName("Compte rendu été.pdf")).toBe("Compte rendu été.pdf");
  });

  it("un chemin ne garde que son dernier élément, sans point en tête", () => {
    expect(sharedName("../../databases/session.enc")).toBe("session.enc");
    expect(sharedName("C:\\Users\\moi\\note.txt")).toBe("note.txt");
    expect(sharedName("..")).toBe("Fichier partagé");
    expect(sharedName(".bashrc")).toBe("bashrc");
    expect(sharedName("dossier/")).toBe("Fichier partagé");
  });

  it("un caractère invisible, de contrôle ou qui renverse l’écriture devient « _ »", () => {
    expect(sharedName("photo\u202Egpj.exe")).toBe("photo_gpj.exe");
    expect(sharedName("a\u0000b\nc.pdf")).toBe("a_b_c.pdf");
    expect(sharedName("seul\uD83D.png")).toBe("seul_.png");
  });

  it("trop long, il est coupé et garde son extension", () => {
    const name = sharedName(`${"é".repeat(500)}.jpeg`);
    expect(Array.from(name)).toHaveLength(120);
    expect(name.endsWith("é.jpeg")).toBe(true);
  });

  it("vide, il en reçoit un", () => {
    expect(sharedName("")).toBe("Fichier partagé");
  });
});

it("un type n’est gardé que s’il en a la forme", () => {
  expect(sharedType("image/JPEG")).toBe("image/jpeg");
  expect(sharedType("application/vnd.oasis.opendocument.text")).toBe("application/vnd.oasis.opendocument.text");
  for (const wrong of ["image/*", "text/html; charset=utf-8", "x", "a/b\r\nc: d", ""]) expect(sharedType(wrong)).toBe("");
});

it("un texte perd ses caractères de contrôle, pas ses lignes", () => {
  expect(sharedText("  un\r\ndeux\u0007\ttrois\u0000\n")).toBe("un\ndeux\ttrois");
});

describe("description donnée par Android", () => {
  it("fichiers gardés et refusés, avec la raison du refus", () => {
    const share = readManifest({
      id: "a",
      limit: 20 * 1024 * 1024,
      files: [
        { name: "a.jpg", type: "image/jpeg", size: 12 },
        { name: "film.mp4", type: "video/mp4", size: 99_000_000, refused: "taille" },
        { name: "b.pdf", size: 5, refused: "autre chose" },
      ],
      skipped: 2,
      cut: true,
    });
    expect(share?.files.map((f) => [f.index, f.name, f.refused])).toEqual([
      [0, "a.jpg", null],
      [1, "film.mp4", `trop volumineux, ${formatMib(20 * 1024 * 1024)} au plus`],
      [2, "b.pdf", "illisible"],
    ]);
    expect(share?.notes).toHaveLength(2);
    expect(share && usable(share)).toBe(true);
    expect(share && shareTitle(share)).toBe("3 fichiers");
  });

  it("une description sans identifiant ne vaut rien ; des champs d’un autre type valent vide", () => {
    expect(readManifest({ files: [] })).toBeNull();
    const share = readManifest({ id: "a", text: 12, files: "non" });
    expect(share).toEqual({ id: "a", text: "", files: [], notes: [] });
    expect(share && usable(share)).toBe(false);
  });
});
