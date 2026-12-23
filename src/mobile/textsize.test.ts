// Taille du texte du système (#953, #1003) : l'échelle tirée du corps de texte d'iOS, ou
// donnée par Android.

import { describe, expect, it } from "vitest";
import { clampScale, textScale } from "./textsize";

describe("textScale", () => {
  it("1 au réglage par défaut d'iOS (17 px)", () => {
    expect(textScale(17)).toBe(1);
  });
  it("suit les tailles ordinaires, plus petites ou plus grandes", () => {
    expect(textScale(14)).toBeCloseTo(14 / 17);
    expect(textScale(23)).toBeCloseTo(23 / 17);
  });
  it("s'arrête à 200 % pour les tailles d'accessibilité, et à 80 % vers le bas", () => {
    expect(textScale(33)).toBeCloseTo(33 / 17);
    expect(textScale(53)).toBe(2);
    expect(textScale(10)).toBe(0.8);
  });
  it("1 quand la taille ne se lit pas", () => {
    expect(textScale(Number.NaN)).toBe(1);
    expect(textScale(0)).toBe(1);
  });
});

describe("clampScale, l'échelle de police d'Android (#1003)", () => {
  it("reprend l'échelle du téléphone, entre 80 % et 200 %", () => {
    expect(clampScale(1)).toBe(1);
    expect(clampScale(1.3)).toBe(1.3);
    expect(clampScale(2.4)).toBe(2);
    expect(clampScale(0.5)).toBe(0.8);
  });
  it("1 quand elle ne se lit pas", () => {
    expect(clampScale(0)).toBe(1);
    expect(clampScale(Number.NaN)).toBe(1);
  });
});
