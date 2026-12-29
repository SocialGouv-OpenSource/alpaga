// @vitest-environment jsdom
// Le champ « Modèle » de la Synthèse (#1670) : la liste réduite par la saisie, le clavier, le nom
// hors de la liste, et ce que les lecteurs d'écran en lisent.

import { act, useState } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import type { DigestModel } from "../lib/types";
import { ModelField } from "./ModelField";

const MODELS: DigestModel[] = ["mistral-large", "deepseek-v3.2", "deepseek-v4-pro", "deepseek-v4-flash"].map((id) => ({ id, tools: null }));

let host: HTMLDivElement;
let root: Root;
let chosen: string[] = [];

function Harness({ initial, models }: { initial: string; models: DigestModel[] | null }) {
  const [value, setValue] = useState(initial);
  return (
    <>
      <ModelField
        id="modele"
        value={value}
        models={models}
        describedBy="aide"
        onChange={(model) => {
          chosen.push(model);
          setValue(model);
        }}
      />
      <button type="button">Ailleurs</button>
    </>
  );
}

const input = () => document.getElementById("modele") as HTMLInputElement;
const options = () => [...document.querySelectorAll<HTMLElement>('[role="option"]')];
const names = () => options().map((option) => option.textContent);
/** L'option désignée, telle qu'un lecteur d'écran la suit : par l'identifiant que donne le champ. */
const active = () => {
  const id = input().getAttribute("aria-activedescendant");
  return id === null ? null : (document.getElementById(id)?.textContent ?? "introuvable");
};

async function start(initial = "", models: DigestModel[] | null = MODELS) {
  await act(async () => root.render(<Harness initial={initial} models={models} />));
  await act(async () => input().focus());
}
/** Une touche, rendue : `true` si le champ l'a prise pour lui. */
async function press(key: string, over: KeyboardEventInit = {}) {
  const event = new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, ...over });
  await act(async () => void input().dispatchEvent(event));
  return event.defaultPrevented;
}
async function type(value: string) {
  await act(async () => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")?.set?.call(input(), value);
    input().dispatchEvent(new Event("input", { bubbles: true }));
  });
}

describe("le champ « Modèle » de la Synthèse (#1670)", () => {
  beforeEach(() => {
    (globalThis as unknown as { IS_REACT_ACT_ENVIRONMENT: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
    chosen = [];
    host = document.createElement("div");
    document.body.append(host);
    root = createRoot(host);
  });
  afterEach(async () => {
    await act(async () => root.unmount());
    host.remove();
  });

  it("sans liste, un champ de texte ordinaire : aucun choix annoncé, les flèches et Entrée ne sont pas prises", async () => {
    await start("", null);
    for (const name of ["role", "aria-expanded", "aria-controls", "aria-autocomplete"]) expect(input().getAttribute(name), name).toBeNull();
    expect(document.querySelectorAll("button")).toHaveLength(1);
    await type("modele-saisi");
    expect(await press("ArrowDown")).toBe(false);
    expect(await press("Enter")).toBe(false);
    expect(options()).toHaveLength(0);
    expect(chosen).toEqual(["modele-saisi"]);
  });

  it("la prise du focus n'ouvre rien ; la flèche ouvre toute la liste, sur le modèle choisi, et Entrée choisit", async () => {
    await start("deepseek-v3.2");
    expect(input().getAttribute("aria-expanded")).toBe("false");
    expect(await press("ArrowDown")).toBe(true);
    expect(input().getAttribute("aria-expanded")).toBe("true");
    expect(names()).toHaveLength(4);
    expect(active()).toBe("deepseek-v3.2");
    await press("ArrowDown");
    expect(active()).toBe("deepseek-v4-pro");
    expect(options().filter((option) => option.getAttribute("aria-selected") === "true").map((o) => o.textContent)).toEqual(["deepseek-v4-pro"]);
    expect(await press("Enter")).toBe(true);
    expect(input().value).toBe("deepseek-v4-pro");
    expect(options()).toHaveLength(0);
    expect(document.activeElement).toBe(input());
  });

  it("sans modèle choisi : la flèche du bas part du premier, celle du haut du dernier, sans sortir de la liste", async () => {
    await start();
    await press("ArrowDown");
    expect(active()).toBe("mistral-large");
    await press("Escape");
    await press("ArrowUp");
    expect(active()).toBe("deepseek-v4-flash");
    await press("ArrowDown");
    expect(active()).toBe("deepseek-v4-flash");
  });

  it("la saisie réduit la liste sans rien désigner : Entrée garde le nom tapé", async () => {
    await start();
    await type("deepseek v4");
    expect(names()).toEqual(["deepseek-v4-pro", "deepseek-v4-flash"]);
    expect(active()).toBeNull();
    expect(document.querySelector('[role="status"]')?.textContent).toBe("2 modèles trouvés");
    await type("deepseek-v4");
    expect(await press("Enter")).toBe(true);
    expect(input().value).toBe("deepseek-v4");
    expect(options()).toHaveLength(0);
    // Entrée, liste fermée, n'est plus prise.
    expect(await press("Enter")).toBe(false);
  });

  it("remonter au-dessus de la première option rend la main au nom tapé", async () => {
    await start();
    await type("deepseek");
    await press("ArrowDown");
    expect(active()).toBe("deepseek-v3.2");
    await press("ArrowUp");
    expect(active()).toBeNull();
    await press("Enter");
    expect(input().value).toBe("deepseek");
  });

  it("un nom hors de la liste : dit, gardé, et rien n'est annoncé comme ouvert", async () => {
    await start();
    await type("modele-maison");
    expect(options()).toHaveLength(0);
    expect(input().getAttribute("aria-expanded")).toBe("false");
    expect(document.body.textContent).toContain("Aucun modèle du service ne porte ce nom. Il sera demandé tel que vous l’avez saisi.");
    expect(document.querySelector('[role="status"]')?.textContent).toBe("Aucun modèle trouvé");
    expect(input().value).toBe("modele-maison");
  });

  it("Échap referme la liste et s'arrête là ; liste fermée, il passe", async () => {
    await start("deepseek-v3.2");
    const seen: string[] = [];
    const listener = (e: KeyboardEvent) => void seen.push(e.key);
    document.addEventListener("keydown", listener, true);
    await press("ArrowDown");
    seen.length = 0;
    expect(await press("Escape")).toBe(true);
    expect(options()).toHaveLength(0);
    expect(seen).toEqual([]);
    expect(input().value).toBe("deepseek-v3.2");
    expect(await press("Escape")).toBe(false);
    expect(seen).toEqual(["Escape"]);
    document.removeEventListener("keydown", listener, true);
  });

  it("le bouton ouvre et ferme la liste entière, sans prendre le focus ni s'ajouter à la tabulation ; le focus parti, elle se ferme", async () => {
    await start("deepseek-v3.2");
    const toggle = document.querySelector<HTMLButtonElement>('button[aria-label="Modèles du service"]')!;
    expect(toggle.tabIndex).toBe(-1);
    await act(async () => toggle.click());
    expect(names()).toHaveLength(4);
    expect(document.activeElement).toBe(input());
    await act(async () => toggle.click());
    expect(options()).toHaveLength(0);
    await act(async () => toggle.click());
    await act(async () => [...document.querySelectorAll("button")].find((b) => b.textContent === "Ailleurs")!.focus());
    expect(options()).toHaveLength(0);
  });

  it("une saisie en cours de composition garde ses touches", async () => {
    await start();
    await type("deep");
    await press("ArrowDown");
    expect(await press("Enter", { isComposing: true })).toBe(false);
    expect(input().value).toBe("deep");
    expect(options().length).toBeGreaterThan(0);
  });

  it("la liste retirée (service revérifié) puis rendue ne se rouvre que sur un geste vu", async () => {
    await start("deepseek-v3.2");
    await press("ArrowDown");
    await act(async () => root.render(<Harness initial="" models={null} />));
    expect(options()).toHaveLength(0);
    await act(async () => root.render(<Harness initial="" models={MODELS} />));
    expect(options()).toHaveLength(0);
  });
});
