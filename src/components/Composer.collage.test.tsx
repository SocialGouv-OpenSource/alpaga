// @vitest-environment jsdom
// Annuler un collage mis en forme (#1775) : le texte brut revient après cette annulation, et après
// elle seulement. Les vraies annulations du navigateur sont dans `e2e/bureau/collage.spec.ts` ;
// ici, elles sont imitées une à une, pour les suites que Playwright ne sait pas produire partout.

import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

// jsdom n’a ni `matchMedia`, que le thème lit dès son chargement, ni l’édition du navigateur, que
// `retype` demande : le texte entre à la place de la sélection, et le champ le dit.
window.matchMedia = ((media: string) => ({ media, matches: false, addEventListener() {} })) as unknown as typeof matchMedia;
document.execCommand = (_command, _ui, text = "") => {
  const { value, selectionStart: from, selectionEnd: to } = field();
  write(value.slice(0, from) + text + value.slice(to), "insertText");
  field().setSelectionRange(from + text.length, from + text.length);
  return true;
};
(globalThis as Record<string, unknown>).IS_REACT_ACT_ENVIRONMENT = true;
globalThis.ResizeObserver ??= class {
  observe() {}
  unobserve() {}
  disconnect() {}
} as unknown as typeof ResizeObserver;
const { Composer } = await import("./Composer");
const { setState } = await import("../lib/store");

const KEY = "!essai:exemple.test";
let root: Root;
const field = () => document.querySelector("textarea")!;
const draft = (text: string) => act(async () => setState({ drafts: { [KEY]: text } }));
// Les images, tenues par l’essai (#1988) : l’app n’en obtient une qu’à l’appel de `frame()`. Elle
// écrit le texte brut à l’image suivante (`undoRich`) ; laissée au navigateur, cette image pouvait
// venir au milieu de l’essai, ses deux annulations à peine commencées, sur une machine chargée.
let frames: FrameRequestCallback[] = [];
window.requestAnimationFrame = (callback: FrameRequestCallback) => frames.push(callback);
const frame = () =>
  act(async () => {
    const due = frames;
    frames = [];
    for (const callback of due) callback(0);
  });

/** Le navigateur vient de donner cette valeur au champ. */
function write(value: string, inputType: string) {
  Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value")!.set!.call(field(), value);
  field().dispatchEvent(new InputEvent("input", { inputType, bubbles: true }));
}
const input = (value: string, inputType: string) => act(async () => write(value, inputType));

const paste = () =>
  act(async () => {
    field().focus();
    field().setSelectionRange(field().value.length, field().value.length);
    const event = new Event("paste", { bubbles: true, cancelable: true });
    const data: Record<string, string> = { "text/html": "<p>un <b>mot</b></p>", "text/plain": "un mot" };
    Object.assign(event, { clipboardData: { getData: (type: string) => data[type] ?? "", files: [] } });
    field().dispatchEvent(event);
  });

beforeEach(async () => {
  frames = [];
  document.body.innerHTML = "<div></div>";
  root = createRoot(document.body.firstElementChild!);
  await act(async () => root.render(<Composer draftKey={KEY} label="Message" placeholder="" onSend={vi.fn()} />));
});
afterEach(async () => {
  await act(async () => root.unmount());
  setState({ drafts: {} });
});

it("l’annulation du collage rend le texte brut, la suivante l’enlève", async () => {
  await draft("Vu : ");
  await paste();
  expect(field().value).toBe("Vu : un **mot**");
  await input("Vu : ", "historyUndo");
  await frame();
  expect(field().value).toBe("Vu : un mot");
  await input("Vu : ", "historyUndo");
  await frame();
  expect(field().value).toBe("Vu : ");
});

it("une annulation qui défait aussi la frappe d’avant n’est pas interrompue", async () => {
  await draft("Vu : ");
  await paste();
  await input("Vu : ", "historyUndo");
  // Rien ne s’écrit entre deux pas d’une même annulation.
  expect(field().value).toBe("Vu : ");
  await input("", "historyUndo");
  await frame();
  expect(field().value).toBe("");
});

it("le message envoyé, annuler la frappe suivante ne ramène pas l’ancien collage", async () => {
  await paste();
  expect(field().value).toBe("un **mot**");
  await draft("");
  await input("bonjour", "insertText");
  await input("", "historyUndo");
  await frame();
  expect(field().value).toBe("");
});

it("une adresse collée sur un texte en fait un lien, mais pas sur une mention choisie (#2005)", async () => {
  const choisir = async (texte: string, choix: string) => {
    await draft(texte);
    let pris = false;
    await act(async () => {
      field().focus();
      field().setSelectionRange(texte.indexOf(choix), texte.indexOf(choix) + choix.length);
      const event = new Event("paste", { bubbles: true, cancelable: true });
      Object.assign(event, { clipboardData: { getData: (type: string) => (type === "text/plain" ? "https://exemple.fr/note" : ""), files: [] } });
      pris = !field().dispatchEvent(event);
    });
    return pris;
  };
  setState({ mentionRefs: { [KEY]: [{ label: "@Marie", userId: "@marie:exemple.test" }] } });
  expect(await choisir("Voir avec @Marie ici", "avec @Marie")).toBe(false);
  expect(await choisir("Voir avec @Marie ici", "ici")).toBe(true);
  expect(field().value).toBe("Voir avec @Marie [ici](https://exemple.fr/note)");
  setState({ mentionRefs: {} });
});
