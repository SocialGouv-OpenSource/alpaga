// @vitest-environment jsdom
//
// Liste des canaux au clavier (#1920) : un seul arrêt de Tab, et un focus qui ne se perd pas quand
// sa rangée change de place ou disparaît. Les touches, elles, sont essayées dans un navigateur
// (e2e/bureau/liste-clavier.spec.ts).

import { act, useRef } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it } from "vitest";
import { onChannelListKey, useChannelList } from "./channellist";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

type Sections = Record<string, string[]>;

function List({ sections, open }: { sections: Sections; open?: string }) {
  const ref = useRef<HTMLDivElement>(null);
  useChannelList(ref);
  return (
    <div ref={ref} onKeyDown={onChannelListKey}>
      {Object.entries(sections).map(([name, rows]) => (
        <div key={name}>
          <div className="section-head">
            <button data-stop={`section:${name}`}>{name}</button>
            <button>{`Nouveau dans ${name}`}</button>
          </div>
          {rows.map((row) => (
            <div key={row} role="listitem">
              <button data-stop={`canal:${row}`} aria-current={row === open ? "page" : undefined}>
                {row}
              </button>
              <button>{`Options de ${row}`}</button>
            </div>
          ))}
        </div>
      ))}
    </div>
  );
}

let host: HTMLElement;
let root: Root;
const show = (sections: Sections, open?: string) => act(async () => root.render(<List sections={sections} open={open} />));
const button = (name: string) => [...host.querySelectorAll("button")].find((b) => b.textContent === name)!;
const reached = () => [...host.querySelectorAll("button")].filter((b) => b.tabIndex >= 0).map((b) => b.textContent);
const focused = () => document.activeElement?.textContent;

beforeEach(() => {
  host = document.body.appendChild(document.createElement("div"));
  root = createRoot(host);
});
afterEach(() => {
  act(() => root.unmount());
  host.remove();
});

it("Tab n'atteint que la rangée du canal ouvert et ses options", async () => {
  await show({ Canaux: ["annonces", "café"], Projets: ["atlas"] }, "café");
  expect(reached()).toEqual(["café", "Options de café"]);
  button("atlas").focus();
  expect(reached()).toEqual(["atlas", "Options de atlas"]);
});

it("un canal ouvert d'ailleurs redevient l'arrêt ; sans canal ouvert, la première rangée", async () => {
  await show({ Canaux: ["annonces", "café"] }, "café");
  button("annonces").focus();
  button("annonces").blur();
  expect(reached()).toEqual(["annonces", "Options de annonces"]);
  await show({ Canaux: ["annonces", "café", "atlas"] }, "atlas");
  expect(reached()).toEqual(["atlas", "Options de atlas"]);
  await show({ Canaux: ["annonces"] });
  expect(reached()).toEqual(["Canaux", "Nouveau dans Canaux"]);
});

it("une rangée qui change de section garde le focus, sur le même bouton", async () => {
  await show({ "Non lus": ["annonces", "café"], Canaux: ["atlas"] }, "atlas");
  button("café").focus();
  await show({ "Non lus": ["annonces"], Canaux: ["atlas", "café"] }, "atlas");
  expect(focused()).toBe("café");
  button("Options de café").focus();
  await show({ "Non lus": ["annonces", "café"], Canaux: ["atlas"] }, "atlas");
  expect(focused()).toBe("Options de café");
  expect(reached()).toEqual(["café", "Options de café"]);
});

it("une rangée qui disparaît laisse le focus à celle qui a pris sa place", async () => {
  await show({ Canaux: ["annonces", "café", "atlas"] }, "annonces");
  button("Options de café").focus();
  await show({ Canaux: ["annonces", "atlas"] }, "annonces");
  expect(focused()).toBe("atlas");
  await show({ Canaux: ["annonces"] }, "annonces");
  expect(focused()).toBe("annonces");
});

it("le focus qui était ailleurs, ou nulle part, n'est pas pris", async () => {
  await show({ Canaux: ["annonces", "café"] }, "annonces");
  button("café").focus();
  button("café").blur();
  await new Promise((done) => setTimeout(done));
  await show({ Canaux: ["annonces"] }, "annonces");
  expect(document.activeElement).toBe(document.body);
});
