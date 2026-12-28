// La découpe du son en phrases, sans micro.

import { describe, expect, it } from "vitest";
import { CADENCE, Phrases, convertir } from "../../src-tauri/src/parc/phrases.js";

const bloc = (niveau: number) => new Float32Array(1024).map((_, i) => (i % 2 ? niveau : -niveau));
/** Pousse des blocs d'une seconde de voix, de silence… et rend les phrases, en secondes. */
function decouper(cadence: number, suite: [secondes: number, niveau: number][]) {
  const phrases: number[] = [];
  const p = new Phrases(cadence, (son) => phrases.push(son.length / CADENCE));
  for (const [secondes, niveau] of suite) for (let i = 0; i < (secondes * cadence) / 1024; i++) p.pousser(bloc(niveau));
  return phrases;
}

describe("phrases du PARC", () => {
  it("une pause sépare deux phrases, avec le début des mots", () => {
    const [une, deux, ...reste] = decouper(48000, [[0.6, 0], [0.8, 0.07], [1, 0], [1.2, 0.07], [1, 0]]);
    expect(reste).toEqual([]);
    // 0,33 s d'avant, la voix, puis 0,64 s de silence.
    expect(une).toBeCloseTo(0.8 + 0.33 + 0.64, 1);
    expect(deux).toBeGreaterThan(1.8);
  });

  it("le silence et les bruits brefs ne font pas de phrase", () => {
    expect(decouper(48000, [[3, 0.001]])).toEqual([]);
    expect(decouper(48000, [[0.5, 0], [0.06, 0.1], [1, 0]])).toEqual([]);
  });

  it("une phrase ne dépasse pas dix secondes", () => {
    const phrases = decouper(44100, [[0.5, 0], [23, 0.07], [1, 0]]);
    expect(phrases.length).toBe(3);
    expect(Math.max(...phrases)).toBeLessThanOrEqual(10.1);
  });

  it("le son sort à 16 kHz, 16 bits, sans déborder", () => {
    const son = convertir([new Float32Array(4800).fill(2), new Float32Array(4800).fill(-2)], 48000);
    expect(son.length).toBe(3200);
    expect([son[0], son[3199]]).toEqual([32767, -32767]);
  });
});
