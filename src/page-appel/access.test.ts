// @vitest-environment jsdom
// Les critères du RGAA qui se vérifient sans personne. Ce qui demande une oreille ou un œil est
// dans docs/recette.md.

import { expect, it } from "vitest";
import html from "./index.html?raw";

// Vitest rend vide un CSS importé : il se lit sur le disque. Ces essais n'ont pas les types de Node.
declare const process: { getBuiltinModule(name: "node:fs"): { readFileSync(path: string, encoding: "utf8"): string } };
const css = process.getBuiltinModule("node:fs").readFileSync("src/page-appel/page.css", "utf8");
const page = new DOMParser().parseFromString(html, "text/html");
const all = <T extends Element>(selector: string) => [...page.querySelectorAll<T>(selector)];

it("la page dit sa langue et son titre, avec un seul titre principal et une zone principale", () => {
  expect(page.documentElement.lang).toBe("fr");
  expect(page.title).not.toBe("");
  expect([all("h1").length, all("main").length]).toEqual([1, 1]);
});

it("chaque bouton et chaque case a un nom, et les dessins sont ignorés des lecteurs d'écran", () => {
  for (const button of all("button")) expect(button.textContent!.trim(), button.id).not.toBe("");
  for (const input of all<HTMLInputElement>("input")) expect(input.closest("label")?.textContent?.trim(), input.id).toBeTruthy();
  const template = page.querySelector("template")!.content;
  for (const drawing of [...all("svg"), ...template.querySelectorAll("svg")]) {
    expect(drawing.closest('[aria-hidden="true"]')).not.toBeNull();
  }
});

it("rien ne se fait ailleurs que sur un bouton ou une case, dans l'ordre de la page", () => {
  expect(all("[tabindex], [onclick], a")).toEqual([]);
});

it("les changements d'état ont leur zone annoncée", () => {
  const roles = ["status", "problem", "network", "announce"].map((id) => {
    const element = page.getElementById(id)!;
    return element.getAttribute("role") ?? element.getAttribute("aria-live");
  });
  expect(roles).toEqual(["status", "alert", "status", "polite"]);
});

/** Les couleurs de `page.css`, en clair puis en sombre. */
function themes(): Record<string, string>[] {
  const read = (block: string) =>
    Object.fromEntries([...block.matchAll(/--([a-z-]+): (#[0-9a-f]+);/g)].map(([, name, colour]) => [name, colour]));
  const [light, dark] = css.split("@media (prefers-color-scheme: dark)");
  return [read(light), { ...read(light), ...read(dark.split("\n}\n")[0]) }];
}

function luminance(colour: string): number {
  const hex = colour.length === 4 ? [...colour.slice(1)].map((c) => c + c).join("") : colour.slice(1);
  const [r, g, b] = [0, 2, 4]
    .map((at) => parseInt(hex.slice(at, at + 2), 16) / 255)
    .map((c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4));
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function contrast(a: string, b: string): number {
  const [low, high] = [luminance(a), luminance(b)].sort((x, y) => x - y);
  return (high + 0.05) / (low + 0.05);
}

it("les textes ont un contraste d'au moins 4,5, les contours utiles d'au moins 3, dans les deux thèmes", () => {
  const texts = [["text", "bg"], ["text", "side"], ["text", "raised"], ["muted", "bg"], ["muted", "side"], ["warn-text", "warn-bg"], ["error-text", "error-bg"], ["error-text", "raised"]];
  const outlines = [["edge", "bg"], ["edge", "raised"], ["link", "bg"], ["link", "side"]];
  const low: string[] = [];
  for (const [index, theme] of themes().entries()) {
    const check = (front: string, back: string, least: number) => {
      const ratio = contrast(theme[front], theme[back]);
      if (!(ratio >= least)) low.push(`${index ? "sombre" : "clair"} ${front} sur ${back} : ${ratio.toFixed(2)}`);
    };
    for (const [front, back] of texts) check(front, back, 4.5);
    for (const [front, back] of outlines) check(front, back, 3);
    // Le texte blanc des boutons pleins et des initiales.
    for (const back of ["primary", "danger"]) if (contrast("#fff", theme[back]) < 4.5) low.push(`blanc sur ${back}`);
  }
  expect(low).toEqual([]);
  expect(css).toContain(".tuile.parle { outline: 3px solid var(--link)");
});
