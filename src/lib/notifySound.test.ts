import { beforeEach, describe, expect, it, vi } from "vitest";
import { alpagaChime, audioVolume, forgetChosenSound, soundBlob } from "./notifySound";

function samples(wav: Uint8Array): Int16Array {
  return new Int16Array(wav.buffer.slice(44));
}

describe("le son d'Alpaga (#993)", () => {
  const wav = alpagaChime();
  const view = new DataView(wav.buffer);
  const text = (offset: number, length: number) =>
    String.fromCharCode(...wav.slice(offset, offset + length));

  it("est un WAV PCM 16 bits mono à 44,1 kHz, d'une demi-seconde environ", () => {
    expect(text(0, 4)).toBe("RIFF");
    expect(view.getUint32(4, true)).toBe(wav.length - 8);
    expect(text(8, 4)).toBe("WAVE");
    expect(text(12, 4)).toBe("fmt ");
    expect(view.getUint16(20, true)).toBe(1);
    expect(view.getUint16(22, true)).toBe(1);
    expect(view.getUint32(24, true)).toBe(44_100);
    expect(view.getUint16(34, true)).toBe(16);
    expect(text(36, 4)).toBe("data");
    expect(view.getUint32(40, true)).toBe(wav.length - 44);
    const seconds = (wav.length - 44) / 2 / 44_100;
    expect(seconds).toBeGreaterThan(0.3);
    expect(seconds).toBeLessThan(0.8);
  });

  it("s'entend, sans saturer, sans clic au début et finit en silence", () => {
    const s = samples(wav);
    const peak = s.reduce((max, v) => Math.max(max, Math.abs(v)), 0);
    expect(peak).toBeGreaterThan(0.75 * 32_767);
    expect(peak).toBeLessThanOrEqual(0.8 * 32_767 + 1);
    // Attaque de 5 ms : les premiers points restent bas.
    expect(Math.abs(s[0])).toBe(0);
    expect(Math.max(...Array.from(s.slice(0, 44), Math.abs))).toBeLessThan(0.3 * 32_767);
    // Les 10 dernières ms : presque rien.
    const tail = s.slice(s.length - 441);
    expect(Math.max(...Array.from(tail, Math.abs))).toBeLessThan(0.02 * 32_767);
  });

  it("est le même à chaque fois", () => {
    expect(alpagaChime()).toEqual(wav);
  });
});

describe("volume (#993)", () => {
  it("passe de 0 à 100 à 0 à 1, borné", () => {
    expect(audioVolume(0)).toBe(0);
    expect(audioVolume(80)).toBe(0.8);
    expect(audioVolume(100)).toBe(1);
    expect(audioVolume(150)).toBe(1);
    expect(audioVolume(-5)).toBe(0);
    expect(audioVolume(Number.NaN)).toBe(0);
  });
});

describe("le son à jouer (#993)", () => {
  beforeEach(() => forgetChosenSound());

  it("sans son choisi : le son d'Alpaga, sans rien demander au moteur", async () => {
    const load = vi.fn<() => Promise<ArrayBuffer>>();
    const blob = await soundBlob(null, load);
    expect(blob.type).toBe("audio/wav");
    expect(new Uint8Array(await blob.arrayBuffer())).toEqual(alpagaChime());
    expect(load).not.toHaveBeenCalled();
  });

  it("le son choisi est lu une fois dans le moteur, avec son type, puis relu quand il change", async () => {
    const bytes = new Uint8Array([1, 2, 3]).buffer;
    const load = vi.fn(async () => bytes);
    const first = await soundBlob("audio/ogg", load);
    expect(first.type).toBe("audio/ogg");
    expect(new Uint8Array(await first.arrayBuffer())).toEqual(new Uint8Array([1, 2, 3]));
    await soundBlob("audio/ogg", load);
    expect(load).toHaveBeenCalledTimes(1);
    // Un autre type : un autre son.
    expect((await soundBlob("audio/mpeg", load)).type).toBe("audio/mpeg");
    expect(load).toHaveBeenCalledTimes(2);
    // Un nouveau son du même type, choisi dans la page.
    forgetChosenSound();
    await soundBlob("audio/mpeg", load);
    expect(load).toHaveBeenCalledTimes(3);
  });

  it("un son choisi illisible dans le moteur : l'erreur remonte", async () => {
    const load = vi.fn(async (): Promise<ArrayBuffer> => {
      throw new Error("le son choisi ne se lit pas");
    });
    await expect(soundBlob("audio/ogg", load)).rejects.toThrow("le son choisi ne se lit pas");
  });
});
