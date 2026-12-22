// Salle Visio tirée par Alpaga (#840) : le format de Visio, et un tirage qui vient du
// générateur cryptographique du système, sans biais. Le lien vaut clé d'accès à la salle.

import { afterEach, describe, expect, it, vi } from "vitest";
import { newVisioRoom, newVisioUrl, suiteLink, visioUrl } from "./suite";

const FORMAT = /^[a-z]{3}-[a-z]{4}-[a-z]{3}$/;

afterEach(() => vi.restoreAllMocks());

describe("nouvelle salle Visio (#840)", () => {
  it("trois lettres, quatre, trois, en minuscules", () => {
    for (let i = 0; i < 200; i++) expect(newVisioRoom()).toMatch(FORMAT);
  });

  it("le tirage vient de crypto.getRandomValues, jamais de Math.random", () => {
    const system = vi.spyOn(globalThis.crypto, "getRandomValues");
    const weak = vi.spyOn(Math, "random");
    newVisioRoom();
    expect(system).toHaveBeenCalled();
    expect(weak).not.toHaveBeenCalled();
  });

  it("chaque octet donne sa lettre ; au-delà de 233, il est rejeté pour ne favoriser aucune lettre", () => {
    // 0 → a, 25 → z, 26 → a, 233 → z ; 234 à 255 sont rejetés.
    const bytes = [0, 25, 26, 233, 234, 255, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10];
    expect(newVisioRoom(() => bytes)).toBe("aza-zbcd-efg");
    // Que des octets rejetés d'abord : le tirage recommence, sans rien inventer.
    const draws = [Array<number>(16).fill(250), Array<number>(16).fill(7)];
    expect(newVisioRoom(() => draws.shift() ?? [])).toBe("hhh-hhhh-hhh");
  });

  it("chaque lettre sort à peu près aussi souvent", () => {
    const seen = new Map<string, number>();
    for (let i = 0; i < 2_600; i++) {
      for (const letter of newVisioRoom().replace(/-/g, "")) seen.set(letter, (seen.get(letter) ?? 0) + 1);
    }
    // 26 000 lettres : 1 000 chacune en moyenne.
    expect(seen.size).toBe(26);
    for (const count of seen.values()) expect(count).toBeGreaterThan(800);
    for (const count of seen.values()) expect(count).toBeLessThan(1_200);
  });

  it("deux tirages ne donnent pas la même salle", () => {
    const rooms = new Set(Array.from({ length: 500 }, () => newVisioRoom()));
    expect(rooms.size).toBe(500);
  });

  it("le lien est celui d'une salle Visio, reconnu comme tel", () => {
    const url = newVisioUrl();
    expect(url).toMatch(/^https:\/\/visio\.numerique\.gouv\.fr\/[a-z]{3}-[a-z]{4}-[a-z]{3}$/);
    expect(visioUrl(url)).toBe(url);
    expect(suiteLink(url)?.service.id).toBe("visio");
  });
});
