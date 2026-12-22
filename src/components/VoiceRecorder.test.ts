// @vitest-environment jsdom
// Message vocal (#964) : la durée affichée, et l'onde envoyée avec le son.

import { describe, expect, it } from "vitest";
import { voiceDuration, waveform } from "./VoiceRecorder";

describe("message vocal (#964)", () => {
  it("la durée en minutes et secondes", () => {
    expect(voiceDuration(0)).toBe("0:00");
    expect(voiceDuration(7_900)).toBe("0:07");
    expect(voiceDuration(135_000)).toBe("2:15");
  });

  it("l'onde : au plus 100 points, de 0 à 1, rapportés au plus fort", () => {
    const levels = Array.from({ length: 450 }, (_, i) => (i % 9) / 40);
    const wave = waveform(levels);
    expect(wave).toHaveLength(100);
    expect(Math.max(...wave)).toBe(1);
    expect(wave.every((v) => v >= 0 && v <= 1)).toBe(true);
    // Un enregistrement court garde ses points, et le silence reste à 0.
    expect(waveform([0.1, 0.2])).toEqual([0.5, 1]);
    expect(waveform([0, 0, 0])).toEqual([0, 0, 0]);
    expect(waveform([])).toEqual([]);
  });
});
