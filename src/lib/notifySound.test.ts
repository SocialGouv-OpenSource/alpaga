import { beforeEach, describe, expect, it, vi } from "vitest";
import { alpagaChime, audioVolume, forgetChosenSound, playCue, soundBlob, soundName } from "./notifySound";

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

describe("le son d'une bannière (#993)", () => {
  beforeEach(() => forgetChosenSound());

  it("est joué au volume demandé par le moteur, avec le son qu'il désigne", async () => {
    const bytes = new Uint8Array([7, 7]).buffer;
    const load = vi.fn(async () => bytes);
    const play = vi.fn(async (_blob: Blob, _volume: number) => {});
    await playCue({ volume: 35, custom: "audio/ogg" }, load, play);
    expect(play).toHaveBeenCalledTimes(1);
    const [blob, volume] = play.mock.calls[0];
    expect(volume).toBe(35);
    expect(blob.type).toBe("audio/ogg");
    expect(new Uint8Array(await blob.arrayBuffer())).toEqual(new Uint8Array([7, 7]));
    await playCue({ volume: 60, custom: null }, load, play);
    expect(play.mock.calls[1][0].type).toBe("audio/wav");
    expect(play.mock.calls[1][1]).toBe(60);
  });

  it("un son choisi pendant un chargement n'est pas masqué par l'ancien", async () => {
    let finish: (bytes: ArrayBuffer) => void = () => {};
    const slow = () => new Promise<ArrayBuffer>((resolve) => (finish = resolve));
    const pending = soundBlob("audio/mpeg", slow);
    // Un nouveau son est choisi pendant la lecture de l'ancien.
    forgetChosenSound();
    finish(new Uint8Array([1]).buffer);
    expect(new Uint8Array(await (await pending).arrayBuffer())).toEqual(new Uint8Array([1]));
    const load = vi.fn(async () => new Uint8Array([2]).buffer);
    const next = await soundBlob("audio/mpeg", load);
    expect(load).toHaveBeenCalledTimes(1);
    expect(new Uint8Array(await next.arrayBuffer())).toEqual(new Uint8Array([2]));
  });
});

describe("le nom d'un son choisi (#993), comme le moteur le garde", () => {
  it("sur une ligne, sans contrôle ni caractère du sens d'écriture", () => {
    expect(soundName("  Cloche\u202e  douce.ogg\n")).toBe("Cloche douce.ogg");
    expect(soundName("a\u0007b.wav")).toBe("ab.wav");
  });

  it("coupé à 100 caractères, et « Son choisi » sans rien de lisible", () => {
    const long = soundName("é".repeat(300));
    expect([...long]).toHaveLength(100);
    expect(long.endsWith("…")).toBe(true);
    expect(soundName("\u200b \u202e")).toBe("Son choisi");
  });

  it("une moitié de caractère seule devient « � »", () => {
    expect(soundName("son\ud83d.wav")).toBe("son\ufffd.wav");
    expect(soundName("son\ud83d\ude00.wav")).toBe("son\ud83d\ude00.wav");
    expect(soundName("son\ude00.wav")).toBe("son\ufffd.wav");
    expect(soundName("\ud83d\ud83d\ude00\ude00.wav")).toBe("\ufffd\ud83d\ude00\ufffd.wav");
  });
});
