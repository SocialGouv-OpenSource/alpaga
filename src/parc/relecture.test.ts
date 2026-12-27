// Quand Le PARC relit ses produits sans qu'on le demande, avec une horloge factice. Le module est
// celui que le moteur embarque pour la page (`src-tauri/src/parc/`).

import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { creerRelecture } from "../../src-tauri/src/parc/relecture.js";

const MINUTE = 60_000;
let demandes = 0;
let rythme: ReturnType<typeof creerRelecture>;

beforeEach(() => {
  vi.useFakeTimers();
  demandes = 0;
  // Comme la page : une lecture part, sa fin vient plus tard.
  rythme = creerRelecture(() => {
    demandes++;
    rythme.partie(false);
  });
});
afterEach(() => vi.useRealTimers());

/** Combien de lectures partent pendant ces minutes. */
const passer = (minutes: number) => {
  const avant = demandes;
  vi.advanceTimersByTime(minutes * MINUTE);
  return demandes - avant;
};

it("devant et réussie : une lecture toutes les cinq minutes", () => {
  rythme.regarder(true);
  rythme.finie(true);
  for (let i = 0; i < 3; i++) {
    expect(passer(4.99)).toBe(0);
    expect(passer(0.01)).toBe(1);
    rythme.finie(true);
  }
});

it("rien ne part avant que la page se sache regardée, ni pendant une lecture", () => {
  rythme.finie(true);
  expect(passer(60)).toBe(0);
  rythme.regarder(true);
  expect(passer(0)).toBe(1);
  expect(passer(60)).toBe(0);
});

it("aucune lecture finie, comme sans source : aucun minuteur", () => {
  rythme.regarder(true);
  rythme.regarder(false);
  rythme.regarder(true);
  expect(vi.getTimerCount()).toBe(0);
});

it("après des échecs : 10, 20, puis 30 minutes au plus ; une réussite remet à 5", () => {
  rythme.regarder(true);
  rythme.finie(false);
  for (const attente of [10, 20, 30, 30]) {
    expect(passer(attente - 0.01)).toBe(0);
    expect(passer(0.01)).toBe(1);
    rythme.finie(false);
  }
  expect(passer(30)).toBe(1);
  rythme.finie(true);
  expect(passer(5)).toBe(1);
});

it("« Actualiser » oublie les échecs d'avant", () => {
  rythme.regarder(true);
  for (let i = 0; i < 3; i++) rythme.finie(false);
  rythme.partie(true);
  expect(vi.getTimerCount()).toBe(0);
  rythme.finie(false);
  expect(passer(9.99)).toBe(0);
  expect(passer(0.01)).toBe(1);
});

it("seul le premier échec est à annoncer, jusqu'à la prochaine réussite", () => {
  expect([false, false, false, true, false].map((reussie) => rythme.finie(reussie))).toEqual([true, false, false, false, true]);
});

it("hors champ, rien ne part ; au retour, une lecture de plus de cinq minutes est refaite aussitôt", () => {
  rythme.regarder(true);
  rythme.finie(true);
  passer(2);
  rythme.regarder(false);
  expect(passer(1)).toBe(0);
  // Trois minutes seulement : elle attend les deux qui restent.
  rythme.regarder(true);
  expect(passer(1.99)).toBe(0);
  expect(passer(0.01)).toBe(1);
  rythme.finie(true);
  rythme.regarder(false);
  expect(passer(60)).toBe(0);
  rythme.regarder(true);
  expect(passer(0)).toBe(1);
});

it("au retour après un échec : aussitôt après cinq minutes, sinon l'attente de l'échec reste", () => {
  rythme.regarder(true);
  rythme.finie(false);
  passer(4);
  rythme.regarder(false);
  rythme.regarder(true);
  expect(passer(5.99)).toBe(0);
  expect(passer(0.01)).toBe(1);
  rythme.finie(false);
  passer(6);
  rythme.regarder(false);
  rythme.regarder(true);
  expect(passer(0)).toBe(1);
});

it("suspendue : ni l'attente ni le retour ne relisent ; seule une lecture partie autrement la réveille", () => {
  rythme.regarder(true);
  rythme.finie(false);
  rythme.suspendre();
  expect(vi.getTimerCount()).toBe(0);
  expect(passer(60)).toBe(0);
  rythme.regarder(false);
  passer(6);
  rythme.regarder(true);
  expect(passer(60)).toBe(0);
  // « Actualiser » : un échec ordinaire reprend l'attente, une réussite aussi.
  rythme.partie(true);
  rythme.finie(false);
  expect(passer(10)).toBe(1);
  rythme.suspendre();
  rythme.finie(true);
  expect(passer(5)).toBe(1);
});

it("redire la même chose ne relance rien", () => {
  rythme.regarder(true);
  rythme.finie(false);
  passer(6);
  rythme.regarder(true);
  expect(passer(3.99)).toBe(0);
  expect(passer(0.01)).toBe(1);
});
