import { afterEach, describe, expect, it, vi } from "vitest";
import {
  attachmentName,
  captionOf,
  copyImage,
  fileMeta,
  fileType,
  forgetVerdicts,
  formatSize,
  imageBox,
  imageMeta,
  knownVerdict,
  playableType,
  scanAttachment,
} from "./attachments";
import type { Attachment, Message, MediaVerdict } from "./types";
import { asciiJson, formatMib } from "./uploads";

const file = (over: Partial<Attachment> = {}): Attachment => ({
  name: "fiche-premiers-pas.pdf",
  size: null,
  mimetype: null,
  width: null,
  height: null,
  ...over,
});

describe("pièces jointes", () => {
  it("tailles à la française", () => {
    // Espaces fines insécables du format français (Intl), sans importance ici.
    const size = (bytes: number) => formatSize(bytes).replace(/\s/g, " ");
    expect(size(1)).toBe("1 octet");
    expect(size(512)).toBe("512 octets");
    expect(size(88_064)).toBe("86 Ko");
    expect(size(1_258_291)).toBe("1,2 Mo");
    expect(size(20 * 1024 * 1024)).toBe("20 Mo");
    expect(size(3 * 1024 ** 3)).toBe("3 Go");
  });

  it("type et taille sur la carte d’un fichier", () => {
    expect(fileType("suivi-canaux.xlsm")).toBe("XLSM");
    expect(fileType("archive.tar.gz")).toBe("GZ");
    expect(fileType("sans-extension")).toBe("");
    expect(fileType("photo.heic-modifiée")).toBe("");
    expect(fileMeta(file({ size: 1_258_291 })).replace(/\s/g, " ")).toBe("PDF · 1,2 Mo");
    expect(fileMeta(file())).toBe("PDF");
    expect(fileMeta(file({ name: "notes" }))).toBe("Fichier");
  });

  it("nom affiché : caractères de contrôle et de mise en forme invisibles remplacés", () => {
    expect(attachmentName("rapport\u202Efdp.exe")).toBe("rapport_fdp.exe");
    expect(attachmentName("photo\u2067gpj.\u2069app")).toBe("photo_gpj._app");
    expect(attachmentName("note\u200F\u200B\uFEFF.txt")).toBe("note___.txt");
    expect(attachmentName("ligne\nsuivante.txt")).toBe("ligne_suivante.txt");
    expect(attachmentName("rapport\u2028final\u2029.pdf")).toBe("rapport_final_.pdf");
    // Le reste ne bouge pas : accents, autres écritures, emojis, espaces.
    const plain = "Compte rendu – équipe 😀 \u05E9\u0628.pdf";
    expect(attachmentName(plain)).toBe(plain);
    // Sous une image et sur la carte.
    expect(imageMeta(file({ name: "plan\u202Egnp.exe", size: 2048 }))).toBe("plan_gnp.exe · 2 Ko");
    expect(fileMeta(file({ name: "rapport\u202Efdp.exe" }))).toBe("EXE");
  });

  it("place d’une image : 360 × 240 au plus, proportions gardées", () => {
    expect(imageBox(file({ width: 1200, height: 540 }))).toEqual({ width: 360, height: 162 });
    expect(imageBox(file({ width: 600, height: 1200 }))).toEqual({ width: 120, height: 240 });
    expect(imageBox(file({ width: 100, height: 50 }))).toEqual({ width: 100, height: 50 });
    // Dimensions inconnues : une place par défaut.
    expect(imageBox(file())).toEqual({ width: 240, height: 160 });
  });

  it("légende : le corps du message s’il diffère du nom du fichier", () => {
    const m = (body: string) => ({ body, attachment: file() }) as Message;
    expect(captionOf(m("fiche-premiers-pas.pdf"))).toBeNull();
    expect(captionOf(m("La fiche à transmettre"))).toBe("La fiche à transmettre");
    expect(captionOf({ body: "texte", attachment: null } as Message)).toBeNull();
  });

  it("un seul verdict demandé par message, oublié à la déconnexion", async () => {
    let calls = 0;
    const scan = async (): Promise<MediaVerdict> => {
      calls++;
      return "blocked";
    };
    const [first, second] = await Promise.all([scanAttachment("$a", scan), scanAttachment("$a", scan)]);
    expect([first, second, calls]).toEqual(["blocked", "blocked", 1]);
    expect(knownVerdict("$a")).toBe("blocked");
    forgetVerdicts();
    expect(knownVerdict("$a")).toBeUndefined();
  });

  it("une analyse impossible n’est pas retenue : on peut réessayer", async () => {
    let fail = true;
    const scan = async (): Promise<MediaVerdict> => {
      if (fail) throw new Error("antivirus injoignable");
      return "clean";
    };
    await expect(scanAttachment("$b", scan)).rejects.toThrow("antivirus injoignable");
    expect(knownVerdict("$b")).toBeUndefined();
    fail = false;
    await expect(scanAttachment("$b", scan)).resolves.toBe("clean");
  });
});

describe("copier l’image", () => {
  afterEach(() => {
    vi.unstubAllGlobals();
    Reflect.deleteProperty(navigator, "clipboard");
  });

  it("écrit dans le presse-papiers dès le clic, avant que l’image n’arrive du moteur", async () => {
    // WebKit n’accepte l’écriture que pendant le geste de l’utilisateur : elle part avec l’image à venir.
    type Item = { data: Record<string, Promise<Blob>> };
    const write = vi.fn(async (items: Item[]) => {
      await items[0].data["image/png"];
    });
    vi.stubGlobal(
      "ClipboardItem",
      class {
        constructor(public data: Record<string, Promise<Blob>>) {}
      },
    );
    Object.defineProperty(navigator, "clipboard", { value: { write }, configurable: true });
    let arrive: (bytes: ArrayBuffer) => void = () => {};
    const done = copyImage(() => new Promise((resolve) => (arrive = resolve)));
    expect(write).toHaveBeenCalledTimes(1);

    // Un PNG passe tel quel.
    arrive(new Uint8Array([0x89, 0x50, 0x4e, 0x47, 13, 10]).buffer);
    await done;
    const png = await write.mock.calls[0][0][0].data["image/png"];
    expect(png.type).toBe("image/png");
    expect(png.size).toBe(6);
  });

  it("un échec du moteur fait échouer la copie", async () => {
    vi.stubGlobal(
      "ClipboardItem",
      class {
        constructor(public data: Record<string, Promise<Blob>>) {}
      },
    );
    const write = async (items: { data: Record<string, Promise<Blob>> }[]) => {
      await items[0].data["image/png"];
    };
    Object.defineProperty(navigator, "clipboard", { value: { write }, configurable: true });
    await expect(copyImage(() => Promise.reject(new Error("image bloquée")))).rejects.toThrow("image bloquée");
  });
});

describe("fichiers joints", () => {
  it("décrit le fichier en JSON ASCII, lisible tel quel par le moteur", () => {
    const description = { name: "réunion 🦙.pdf", roomId: "!a:b", note: "ligne\nsuivante" };
    const header = asciiJson(description);
    expect(header).toMatch(/^[\x20-\x7e]+$/);
    expect(JSON.parse(header)).toEqual(description);
  });

  it("dit les tailles en Mio, comme la limite du serveur", () => {
    expect(formatMib(20 * 1024 * 1024)).toBe("20 Mio");
    expect(formatMib(32.4 * 1024 * 1024)).toBe("32,4 Mio");
    expect(formatMib(250 * 1024 * 1024 + 1)).toBe("250 Mio");
  });
});

describe("son ou vidéo lu dans la conversation (#779)", () => {
  it("garde le type d’un son ou d’une vidéo, jamais un autre", () => {
    expect(playableType("audio/ogg")).toBe("audio/ogg");
    expect(playableType("Video/MP4")).toBe("video/mp4");
    expect(playableType("audio/x-m4a")).toBe("audio/x-m4a");
    expect(playableType("application/ogg")).toBe("application/ogg");
    for (const refused of [null, "", "text/html", "image/svg+xml", "application/javascript", "audio/ogg;<script>", "audio/"]) {
      expect(playableType(refused)).toBe("");
    }
  });
});

