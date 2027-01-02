// Image en grand au doigt (#336) : les calculs du zoom, sans navigateur.

import { describe, expect, it } from "vitest";
import { DISMISS_DISTANCE, FIT, MAX_ZOOM, TAP_ZOOM, clampView, dismisses, doubleTap, turns, zoomTo, type Frame } from "./zoom";

/** Téléphone en hauteur : une image large, de toute la largeur, centrée dans la scène. */
const LARGE: Frame = { cx: 195, cy: 350, width: 390, height: 175, stageWidth: 390, stageHeight: 700 };
/** Une petite image, au milieu de la scène. */
const SMALL: Frame = { cx: 195, cy: 350, width: 100, height: 80, stageWidth: 390, stageHeight: 700 };

/** Où va, à l’écran, le point de l’image qui était en (x, y) à zoom 1. */
function onScreen(view: { zoom: number; x: number; y: number }, frame: Frame, x: number, y: number) {
  return { x: frame.cx + view.x + (x - frame.cx) * view.zoom, y: frame.cy + view.y + (y - frame.cy) * view.zoom };
}

describe("clampView", () => {
  it("zoom 1 ou moins : l’image entière, à sa place", () => {
    expect(clampView({ zoom: 1, x: 40, y: -30 }, LARGE)).toEqual(FIT);
    expect(clampView({ zoom: 0.5, x: 0, y: 0 }, LARGE)).toEqual(FIT);
  });

  it("pas plus de MAX_ZOOM", () => {
    expect(clampView({ zoom: 10, x: 0, y: 0 }, LARGE).zoom).toBe(MAX_ZOOM);
  });

  it("plus large que la scène, l’image la couvre : pas de vide sur les côtés", () => {
    // Zoom 2 : 780 px de large pour 390 ; le décalage va de -195 à 195.
    expect(clampView({ zoom: 2, x: 500, y: 0 }, LARGE).x).toBe(195);
    expect(clampView({ zoom: 2, x: -500, y: 0 }, LARGE).x).toBe(-195);
    expect(clampView({ zoom: 2, x: 120, y: 0 }, LARGE).x).toBe(120);
  });

  it("moins haute que la scène, l’image y reste entière", () => {
    // Zoom 2 : 350 px de haut pour 700 ; son bord haut ne passe pas au-dessus de la scène.
    expect(clampView({ zoom: 2, x: 0, y: -400 }, LARGE).y).toBe(-175);
    expect(clampView({ zoom: 2, x: 0, y: 400 }, LARGE).y).toBe(175);
    expect(clampView({ zoom: 2, x: 0, y: 30 }, LARGE).y).toBe(30);
    // Petite image zoomée, plus petite que la scène dans les deux sens.
    expect(clampView({ zoom: 3, x: 1000, y: 0 }, SMALL).x).toBe(195 - 150);
  });

  it("image hors du centre de la scène : la couvrir peut demander un décalage", () => {
    // Centre à 300 dans une scène de 700 de haut, image de 700 de haut à zoom 1.
    const off: Frame = { cx: 195, cy: 300, width: 390, height: 600, stageWidth: 390, stageHeight: 700 };
    // Zoom 1,2 : 720 px ; le haut ne descend pas sous 0, le bas ne remonte pas au-dessus de 700.
    const y = clampView({ zoom: 1.2, x: 0, y: 0 }, off).y;
    expect(300 + y - 360).toBeLessThanOrEqual(0);
    expect(300 + y + 360).toBeGreaterThanOrEqual(700);
  });
});

describe("zoomTo", () => {
  it("le point pincé reste sous les doigts", () => {
    const at = { x: 250, y: 360 };
    const view = zoomTo(FIT, 2, at, at, LARGE);
    expect(view.zoom).toBe(2);
    const p = onScreen(view, LARGE, at.x, at.y);
    expect(p.x).toBeCloseTo(at.x);
    expect(p.y).toBeCloseTo(at.y);
  });

  it("les doigts qui se déplacent emportent l’image", () => {
    const view = zoomTo(FIT, 2, { x: 195, y: 350 }, { x: 215, y: 360 }, LARGE);
    expect(view).toEqual({ zoom: 2, x: 20, y: 10 });
  });

  it("le zoom reste entre 1 et MAX_ZOOM, sans perdre le point pincé", () => {
    const at = { x: 300, y: 350 };
    const view = zoomTo(FIT, 9, at, at, LARGE);
    expect(view.zoom).toBe(MAX_ZOOM);
    expect(onScreen(view, LARGE, at.x, at.y).x).toBeCloseTo(at.x);
    expect(zoomTo({ zoom: 2, x: 50, y: 0 }, 0.6, at, at, LARGE)).toEqual(FIT);
  });

  it("depuis une vue déjà zoomée", () => {
    const start = zoomTo(FIT, 2, { x: 100, y: 350 }, { x: 100, y: 350 }, LARGE);
    const at = { x: 200, y: 340 };
    const view = zoomTo(start, 3, at, at, LARGE);
    // Le point de l’image sous les doigts avant le pincement y est encore.
    const before = { x: (at.x - LARGE.cx - start.x) / start.zoom, y: (at.y - LARGE.cy - start.y) / start.zoom };
    expect(LARGE.cx + view.x + before.x * view.zoom).toBeCloseTo(at.x);
    expect(LARGE.cy + view.y + before.y * view.zoom).toBeCloseTo(at.y);
  });
});

describe("doubleTap", () => {
  it("zoome sur le point touché, puis revient à l’image entière", () => {
    const at = { x: 120, y: 340 };
    const zoomed = doubleTap(FIT, at, LARGE);
    expect(zoomed.zoom).toBe(TAP_ZOOM);
    expect(onScreen(zoomed, LARGE, at.x, at.y).x).toBeCloseTo(at.x);
    expect(doubleTap(zoomed, at, LARGE)).toEqual(FIT);
  });

  it("près du bord, l’image zoomée couvre encore la scène", () => {
    const zoomed = doubleTap(FIT, { x: 5, y: 350 }, LARGE);
    expect(LARGE.cx + zoomed.x - (LARGE.width * zoomed.zoom) / 2).toBeLessThanOrEqual(0);
    expect(onScreen(zoomed, LARGE, 5, 350).x).toBeCloseTo(5);
  });

  it("touché sur le fond, hors de l’image, le zoom la garde entière dans la scène", () => {
    const zoomed = doubleTap(FIT, { x: 195, y: 50 }, LARGE);
    const half = (LARGE.height * zoomed.zoom) / 2;
    expect(LARGE.cy + zoomed.y - half).toBeGreaterThanOrEqual(0);
    expect(LARGE.cy + zoomed.y + half).toBeCloseTo(LARGE.stageHeight);
  });
});

describe("turns", () => {
  it("assez loin : vers la gauche la suivante, vers la droite la précédente", () => {
    expect(turns(-120, 0, 390)).toBe(1);
    expect(turns(120, 0, 390)).toBe(-1);
    expect(turns(-80, 0, 390)).toBe(0);
  });

  it("plus court, mais vif", () => {
    expect(turns(-40, -0.8, 390)).toBe(1);
    expect(turns(40, 0.8, 390)).toBe(-1);
    expect(turns(-20, -2, 390)).toBe(0);
  });

  it("le doigt revenu vif en sens inverse annule", () => {
    expect(turns(-200, 0.8, 390)).toBe(0);
    expect(turns(200, -0.8, 390)).toBe(0);
  });
});

describe("dismisses", () => {
  it("assez loin vers le bas, ou vite", () => {
    expect(dismisses(DISMISS_DISTANCE + 1, 0)).toBe(true);
    expect(dismisses(60, 1.2)).toBe(true);
  });

  it("pas un petit glissement lent, ni un mouvement vers le haut", () => {
    expect(dismisses(60, 0.1)).toBe(false);
    expect(dismisses(10, 2)).toBe(false);
    expect(dismisses(-200, 2)).toBe(false);
  });
});
