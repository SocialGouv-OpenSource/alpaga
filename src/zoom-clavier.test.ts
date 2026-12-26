// Les scripts qui règlent la taille du texte au clavier et à la molette
// (`src-tauri/src/zoom-clavier.js`, et celui du Mac), devant une fausse fenêtre (#1395).

import { describe, expect, it } from "vitest";
import mac from "../src-tauri/src/zoom-clavier-mac.js?raw";
import ailleurs from "../src-tauri/src/zoom-clavier.js?raw";

type Evenement = Record<string, unknown>;

/** Le script posé dans une fenêtre neuve ; `crans` note ce qu'il demande au moteur. */
function poser(script: string) {
  const ecoutes = new Map<string, (event: Evenement) => void>();
  const crans: number[] = [];
  const invoke = (commande: string, { step }: { step: number }) => {
    expect(commande).toBe("window_zoom");
    crans.push(step);
  };
  new Function("window", script)({
    __TAURI_INTERNALS__: { invoke },
    addEventListener: (type: string, suite: (event: Evenement) => void) => ecoutes.set(type, suite),
  });
  let heure = 1000;
  const envoyer = (type: string, event: Evenement) => ecoutes.get(type)?.(event);
  const touche = (key: string, code: string, avec: Evenement = { ctrlKey: true }) => {
    envoyer("keydown", { key, code, ...avec });
    envoyer("keyup", { key, code, ...avec });
  };
  /** Vrai si la page a été empêchée de défiler. */
  const molette = (wheelDeltaY: number, deltaY = (-wheelDeltaY * 100) / 120, apres = 16, ctrlKey = true) => {
    let retenu = false;
    heure += apres;
    envoyer("wheel", { wheelDeltaY, deltaY, ctrlKey, timeStamp: heure, preventDefault: () => (retenu = true) });
    return retenu;
  };
  return { crans, envoyer, touche, molette };
}

describe("au clavier, sous Windows et Linux", () => {
  it.each([
    ["=", "Equal", 1],
    ["+", "Equal", 1],
    ["+", "NumpadAdd", 1],
    ["-", "Digit6", -1],
    ["-", "NumpadSubtract", -1],
    ["0", "Numpad0", 0],
    ["0", "Digit0", 0],
    ["à", "Digit0", 0],
  ])("Ctrl et « %s » (%s) : %i, une seule fois", (key, code, step) => {
    const { crans, touche } = poser(ailleurs);
    touche(key, code);
    expect(crans).toEqual([step]);
  });

  it("AltGr et « à », qui tapent « @ », ne changent rien", () => {
    const { crans, touche } = poser(ailleurs);
    touche("@", "Digit0", { ctrlKey: true, altKey: true });
    expect(crans).toEqual([]);
  });

  it("sans Ctrl, ou une autre touche : rien", () => {
    const { crans, touche } = poser(ailleurs);
    touche("à", "Digit0", {});
    touche("0", "Digit0", { shiftKey: true });
    touche("ç", "Digit9");
    expect(crans).toEqual([]);
  });

  it("Ctrl Maj 0 dont la page ne voit que la touche relâchée remet la taille", () => {
    const { crans, envoyer } = poser(ailleurs);
    envoyer("keyup", { key: "0", code: "Digit0", ctrlKey: true, shiftKey: true });
    expect(crans).toEqual([0]);
  });
});

describe("à la molette, sous Windows et Linux", () => {
  it("un cran de souris, un cran de taille, dans les deux sens", () => {
    const { crans, molette } = poser(ailleurs);
    expect(molette(120)).toBe(true);
    molette(-120);
    molette(-120);
    expect(crans).toEqual([1, -1, -1]);
  });

  it("Linux : un cran de souris n'y vaut que 40 pixels", () => {
    const { crans, molette } = poser(ailleurs);
    molette(120, -40);
    expect(crans).toEqual([1]);
  });

  it("douze douzièmes de cran font un cran, onze n'en font aucun", () => {
    const { crans, molette } = poser(ailleurs);
    for (let i = 0; i < 11; i++) molette(10);
    expect(crans).toEqual([]);
    molette(10);
    expect(crans).toEqual([1]);
  });

  it("deux crans reçus en un seul événement comptent pour deux", () => {
    const { crans, molette } = poser(ailleurs);
    molette(240);
    expect(crans).toEqual([1, 1]);
  });

  it("un changement de sens ou une pause repart de zéro", () => {
    const { crans, molette } = poser(ailleurs);
    molette(110);
    molette(-20);
    molette(-90);
    expect(crans).toEqual([]);
    molette(-20, undefined, 2000);
    expect(crans).toEqual([]);
  });

  // Relevé dans Chromium : écarter les doigts de moitié (× 1,5).
  it("un pincement suit les doigts, sans un cran par événement", () => {
    const { crans, molette } = poser(ailleurs);
    for (const deltaY of [-3.71, -3.11, -2.91, -2.68, -6.13, -5.52, -4.6, -4.2, -4.1, -3.58]) molette(120, deltaY);
    expect(crans).toEqual([1, 1, 1]);
  });

  it("sans Ctrl, la page défile", () => {
    const { crans, molette } = poser(ailleurs);
    expect(molette(120, -100, 16, false)).toBe(false);
    expect(crans).toEqual([]);
  });
});

describe("sur Mac", () => {
  it("⌘ + agrandit, avec ou sans Maj ; ⌘ =, ⌘ − et ⌘ 0 restent au menu", () => {
    const { crans, touche } = poser(mac);
    touche("+", "Equal", { metaKey: true, shiftKey: true });
    touche("=", "Equal", { metaKey: true, shiftKey: true });
    touche("+", "NumpadAdd", { metaKey: true });
    expect(crans).toEqual([1, 1, 1]);
    touche("=", "Equal", { metaKey: true });
    touche("-", "Minus", { metaKey: true });
    touche("0", "Digit0", { metaKey: true });
    touche("+", "Equal", { ctrlKey: true, metaKey: true });
    touche("+", "Equal", {});
    expect(crans).toEqual([1, 1, 1]);
  });
});
