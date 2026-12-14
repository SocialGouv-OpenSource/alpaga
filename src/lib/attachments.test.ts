import { describe, expect, it } from "vitest";
import { captionOf, fileMeta, fileType, forgetVerdicts, formatSize, imageBox, knownVerdict, scanAttachment } from "./attachments";
import type { Attachment, Message, MediaVerdict } from "./types";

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
