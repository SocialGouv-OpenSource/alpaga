// @vitest-environment jsdom
// Deux personnes du même nom citées dans un message (#1981), de la liste de « @ » au message prêt à
// partir : chacune garde son lien, et les deux sont prévenues. La démo n’a pas d’homonymes.
// Données fictives uniquement.

import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { withMentions } from "../lib/mentions";

// jsdom n’a ni `matchMedia`, ni `scrollIntoView`, ni l’édition du navigateur, que `retype` demande.
Element.prototype.scrollIntoView = () => {};
window.matchMedia = ((media: string) => ({ media, matches: false, addEventListener() {} })) as unknown as typeof matchMedia;
document.execCommand = (_command, _ui, text = "") => {
  const { value, selectionStart: from, selectionEnd: to } = field();
  write(value.slice(0, from) + text + value.slice(to), from + text.length);
  return true;
};
(globalThis as Record<string, unknown>).IS_REACT_ACT_ENVIRONMENT = true;
globalThis.ResizeObserver ??= class {
  observe() {}
  unobserve() {}
  disconnect() {}
} as unknown as typeof ResizeObserver;
const { Composer } = await import("./Composer");
const { getState, setState } = await import("../lib/store");

const KEY = "!essai:exemple.test";
const ATLAS = { userId: "@marie.atlas:exemple.test", name: "Marie Dupont [Atlas]" };
const STUDIO = { userId: "@marie.studio:exemple.test", name: "Marie Dupont [Studio]" };
const STUDIO_2 = { userId: "@marie.studio2:exemple.test", name: "Marie Dupont [Studio]" };
let root: Root;
const field = () => document.querySelector("textarea")!;

function write(value: string, caret: number) {
  Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value")!.set!.call(field(), value);
  field().setSelectionRange(caret, caret);
  field().dispatchEvent(new InputEvent("input", { inputType: "insertText", bubbles: true }));
}

/** Tape « @marie » à la suite du texte, puis choisit cette personne dans la liste. */
async function cite({ userId }: { userId: string }) {
  await act(async () => {
    field().focus();
    write(`${field().value}@marie`, field().value.length + 6);
  });
  const row = [...document.querySelectorAll<HTMLElement>(".mention-option")].find((o) => o.textContent?.includes(userId));
  await act(async () => row!.click());
}

/** Les personnes prévenues par le message tel qu’il partirait. */
const told = () => withMentions(field().value, getState().mentionRefs[KEY] ?? []).mentions?.userIds;

const members = (people: { userId: string; name: string }[]) =>
  act(async () =>
    setState((s) => ({
      mentionable: {
        [KEY]: {
          people: people.map((p) => ({ ...p, avatar: null, invited: false })),
          canMentionRoom: false,
          version: s.membersVersion,
          loadedAt: Date.now(),
        } as unknown as (typeof s.mentionable)[string],
      },
    })),
  );

beforeEach(async () => {
  document.body.innerHTML = "<div></div>";
  root = createRoot(document.body.firstElementChild!);
  await act(async () => root.render(<Composer draftKey={KEY} roomId={KEY} label="Message" placeholder="" onSend={vi.fn()} />));
});
afterEach(async () => {
  await act(async () => root.unmount());
  setState({ drafts: {}, mentionRefs: {}, mentionable: {} });
});

it("la seconde porte son organisation, et les deux sont prévenues", async () => {
  await members([ATLAS, STUDIO]);
  await cite(ATLAS);
  await cite(STUDIO);
  expect(field().value).toBe("@Marie Dupont @Marie Dupont (Studio) ");
  expect(told()).toEqual([ATLAS.userId, STUDIO.userId]);
  // La première, citée de nouveau, garde son texte.
  await cite(ATLAS);
  expect(field().value).toBe("@Marie Dupont @Marie Dupont (Studio) @Marie Dupont ");
});

it("de la même organisation, un numéro les distingue", async () => {
  await members([STUDIO, STUDIO_2]);
  await cite(STUDIO);
  await cite(STUDIO_2);
  expect(field().value).toBe("@Marie Dupont @Marie Dupont (2) ");
  expect(told()).toEqual([STUDIO.userId, STUDIO_2.userId]);
});
