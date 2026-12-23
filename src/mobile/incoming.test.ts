// Partage reçu d’une autre app (#962) : ce que la page fait d’une description venue d’ailleurs.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { getState, setState } from "../lib/store";
import { formatMib } from "../lib/uploads";
import { checkIncoming, readManifest, sharedName, sharedText, sharedType, shareTitle, usable } from "./incoming";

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

describe("un partage perdu, et un plus ancien qui attend", () => {
  const LOST = {
    interrupted: "Un partage a été interrompu avant la fin. Partagez-le à nouveau.",
    failed: "Le partage n’a pas pu être reçu. Il manque peut-être de la place sur le téléphone.",
  };
  let answers: object[] = [];
  let dropped: string[] = [];
  /** Un partage à part pour chaque essai : la page retient celui qui attend. */
  let id = "";
  let count = 0;

  beforeEach(() => {
    vi.useFakeTimers();
    answers = [];
    dropped = [];
    id = `ancien-${++count}`;
    vi.stubGlobal("window", {
      setTimeout: globalThis.setTimeout,
      clearTimeout: globalThis.clearTimeout,
      AlpagaAndroid: {
        pendingShare: () => (answers.length ? JSON.stringify(answers.shift()) : ""),
        dropShare: (id: string) => dropped.push(id),
      },
    });
    setState({ toast: null });
  });
  afterEach(() => {
    vi.unstubAllGlobals();
    vi.useRealTimers();
  });

  it.each(["interrupted", "failed"] as const)("%s : le message reste, même si l’ancien en avait remplacé un autre", async (kind) => {
    answers = [{ [kind]: true }, { id, text: "a", at: Date.now(), replaced: true }];
    await checkIncoming();
    expect(getState().toast).toBe(LOST[kind]);
    expect(dropped).toEqual([]);
  });

  it.each(["interrupted", "failed"] as const)("%s : si l’ancien a plus d’une heure, un seul message dit les deux", async (kind) => {
    answers = [{ [kind]: true }, { id, text: "a", at: Date.now() - 61 * 60_000 }];
    await checkIncoming();
    expect(getState().toast).toBe(`${LOST[kind]} Un autre, reçu il y a plus d’une heure, a été effacé.`);
    expect(dropped).toEqual([id]);
  });

  it("sans perte, le remplacement se dit toujours", async () => {
    answers = [{ id, text: "a", at: Date.now(), replaced: true }];
    await checkIncoming();
    expect(getState().toast).toMatch(/^Ce partage remplace le précédent/);
  });
});
