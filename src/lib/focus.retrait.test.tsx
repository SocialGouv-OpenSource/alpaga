// @vitest-environment jsdom
// Un élément retiré de la page avec le focus le laisse à son voisin (#1959).

import { act, useRef } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

// jsdom n’a pas `matchMedia`, que le tiroir lit dès son chargement.
window.matchMedia = ((media: string) => ({ media, matches: false, addEventListener() {} })) as unknown as typeof matchMedia;
const { neighbours, useFocusHandoff } = await import("./focus");

const after = (el: HTMLElement) => [...neighbours(el, ".item"), document.querySelector("#repli")];

function Item({ name }: { name: string }) {
  const ref = useRef<HTMLButtonElement>(null);
  useFocusHandoff(ref, after);
  return (
    <button ref={ref} className="item" id={name}>
      {name}
    </button>
  );
}

let root: Root;
const show = (...names: string[]) =>
  act(async () =>
    root.render(
      <>
        <button id="repli">repli</button>
        <p>{names.map((name) => <Item key={name} name={name} />)}</p>
      </>,
    ),
  );
const focus = (id: string) => document.getElementById(id)!.focus();
const focused = () => document.activeElement?.id;

beforeEach(async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  const container = document.body.appendChild(document.createElement("div"));
  root = createRoot(container);
  await show("a", "b", "c");
});

afterEach(async () => {
  await act(async () => root.unmount());
  document.body.replaceChildren();
  vi.unstubAllGlobals();
});

it("le suivant prend le focus, sinon le précédent, sinon le repli", async () => {
  focus("b");
  await show("a", "c");
  expect(focused()).toBe("c");
  await show("a");
  expect(focused()).toBe("a");
  await show();
  expect(focused()).toBe("repli");
});

it("une place peut se lire après le retrait : un élément déplacé garde le focus (#2081)", async () => {
  const deplace = (el: HTMLElement) => [() => document.getElementById(el.id), ...after(el)];
  function Mobile() {
    const ref = useRef<HTMLButtonElement>(null);
    useFocusHandoff(ref, deplace);
    return <button ref={ref} className="item" id="mobile" />;
  }
  const ranger = (haut: boolean) =>
    act(async () =>
      root.render(
        <>
          <p>{haut && <Mobile />}</p>
          <p>
            <Item name="a" />
            {!haut && <Mobile />}
          </p>
        </>,
      ),
    );
  await ranger(true);
  focus("mobile");
  await ranger(false);
  expect(focused()).toBe("mobile");
});

it("deux voisins retirés ensemble : le premier encore là le prend", async () => {
  focus("b");
  await show("a");
  expect(focused()).toBe("a");
});

it("le focus était ailleurs : il n’en bouge pas", async () => {
  focus("a");
  await show("a", "c");
  expect(focused()).toBe("a");
});
