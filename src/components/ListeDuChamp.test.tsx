// @vitest-environment jsdom
// Champs de recherche à liste, « Aller à… » et « Transférer » (#1744) : à l'ouverture, le champ
// seul est actif. S'il désigne déjà un résultat (`aria-activedescendant`), Windows donne ce
// résultat pour actif, et le Narrateur garde les touches pour lui. Après une touche, le résultat
// choisi est désigné, pour être annoncé.
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import type { Channel } from "../lib/types";

window.matchMedia ??= ((media: string) => ({
  media,
  matches: false,
  addEventListener() {},
  removeEventListener() {},
})) as unknown as typeof window.matchMedia;
Element.prototype.scrollIntoView ??= () => {};

const { ChannelPicker, QuickSwitcher } = await import("./Dialogs");
const { setState } = await import("../lib/store");

const canal = (id: string, name: string, lastTs: number) =>
  ({ id: `!${id}:exemple.fr`, name, kind: "private", teamIds: [], members: 3, mentions: 0, unread: false, lastTs }) as unknown as Channel;

let root: Root;
const champ = () => document.querySelector<HTMLInputElement>('[role="combobox"]')!;
/** Le résultat que le champ désigne au lecteur d'écran, ou null. */
const dit = () => {
  const id = champ().getAttribute("aria-activedescendant");
  return id === null ? null : document.getElementById(id);
};
const choisi = () => document.querySelector('[role="option"][aria-selected="true"]');
const touche = (key: string) =>
  act(async () => void champ().dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true })));
const taper = (texte: string) =>
  act(async () => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(champ(), texte);
    champ().dispatchEvent(new Event("input", { bubbles: true }));
  });

beforeEach(() => {
  (globalThis as Record<string, unknown>).IS_REACT_ACT_ENVIRONMENT = true;
  document.body.innerHTML = "<div></div>";
  root = createRoot(document.body.firstElementChild!);
  setState({ modalRoom: null, channels: [canal("a", "bonjour", 2), canal("b", "bonsoir", 1)] });
});
afterEach(() => act(async () => root.unmount()));

describe.each([
  ["Aller à…", <QuickSwitcher />],
  ["Transférer", <ChannelPicker label="Transférer vers" placeholder="Canal" busy={null} onPick={async () => null} />],
])("%s", (_, fenetre) => {
  beforeEach(async () => {
    await act(async () => root.render(fenetre));
  });

  it("un lecteur d'écran porte le focus sur un résultat : le choix le suit", async () => {
    const second = document.querySelectorAll<HTMLElement>('[role="option"]')[1];
    await act(async () => second.focus());
    expect(choisi()).toBe(second);
  });

  it("à l'ouverture, le champ a le focus et ne désigne aucun résultat ; le premier reste choisi", () => {
    expect(document.activeElement).toBe(champ());
    expect(dit()).toBeNull();
    expect(champ().hasAttribute("aria-activedescendant")).toBe(false);
    expect(choisi()?.textContent).toContain("bonjour");
  });

  it("↓ puis ↑ : le résultat choisi est désigné", async () => {
    await touche("ArrowDown");
    expect(dit()?.textContent).toContain("bonsoir");
    expect(dit()).toBe(choisi());
    await touche("ArrowUp");
    expect(dit()?.textContent).toContain("bonjour");
    expect(dit()).toBe(choisi());
  });

  it("du texte tapé : le premier résultat trouvé est désigné", async () => {
    await taper("bons");
    expect(dit()?.textContent).toContain("bonsoir");
    expect(dit()).toBe(choisi());
    expect(document.activeElement).toBe(champ());
  });
});
