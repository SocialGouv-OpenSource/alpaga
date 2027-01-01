// @vitest-environment jsdom
// Les erreurs de la page confiées au moteur (#1694) : le type et la place dans le code, jamais le
// texte du message, et rien pour un refus attendu. Données fictives uniquement.

import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const engine = vi.hoisted(() => ({ received: [] as unknown[] }));
vi.mock("./tauri", () => ({
  reportPageError: async (error: unknown) => {
    engine.received.push(error);
    throw new Error("le moteur ne répond pas");
  },
}));

const { Protection } = await import("../components/Protection");
const { onCaughtError, pageErrorReport, watchPageErrors } = await import("./pageErrors");

/** Un texte affiché, comme un vrai défaut peut en mettre dans son message. */
const SECRET = "Camille : rendez-vous à 14 h, salon !abc:exemple.fr";

/** Une erreur et la pile que le navigateur lui donne dans l'app livrée. */
function failure(stack: string, message = SECRET, Kind: ErrorConstructor = TypeError) {
  return Object.assign(new Kind(message), { stack });
}
const webkit = failure("rt@tauri://localhost/assets/main-Dk3f.js:12:3456\nrender@tauri://localhost/assets/main-Dk3f.js:1:2");
const chromium = failure(
  `TypeError: ${SECRET}\n    at rt (http://tauri.localhost/assets/main-Dk3f.js:12:3456)\n    at http://tauri.localhost/assets/main-Dk3f.js:1:2`,
);
const PLACE = { file: "main-Dk3f.js", line: 12, column: 3456 };

watchPageErrors();
const rejected = (reason: unknown) =>
  window.dispatchEvent(Object.assign(new Event("unhandledrejection"), { reason, promise: Promise.resolve() }));

let now = Date.now();
beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date"] });
  // Chaque essai une heure après le précédent : ce qu'il envoie n'a pas déjà été envoyé.
  vi.setSystemTime((now += 3_600_000));
  (globalThis as Record<string, unknown>).IS_REACT_ACT_ENVIRONMENT = true;
  vi.spyOn(console, "error").mockImplementation(() => {});
  engine.received = [];
});
afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
});

it("le type et la place, sur WebKit comme sur Chromium ; rien d’autre", () => {
  for (const error of [webkit, chromium])
    expect(pageErrorReport("error", error)).toEqual({ origin: "error", name: "TypeError", ...PLACE });
});

it("un message qui ressemble à une place dans le code n’est pas lu", () => {
  const message = "\nhttp://tauri.localhost/assets/camille.js:14:30";
  const stack = `TypeError: ${message}\n    at rt (http://tauri.localhost/assets/main-Dk3f.js:12:3456)`;
  expect(pageErrorReport("error", failure(stack, message))).toMatchObject(PLACE);
});

it("un nom d’erreur inventé, une pile absente ou ailleurs : rien n’en est transmis", () => {
  const named = Object.assign(failure(""), { name: SECRET });
  expect(pageErrorReport("error", named)).toEqual({ origin: "error", name: "Other" });
  const elsewhere = failure("f@file:///Users/camille/note.js:3:4");
  expect(pageErrorReport("error", elsewhere)).toEqual({ origin: "error", name: "TypeError" });
});

it("une erreur et une promesse refusée partent ; les refus attendus, non", () => {
  window.dispatchEvent(new ErrorEvent("error", { error: webkit, message: SECRET }));
  rejected(chromium);
  expect(engine.received).toEqual([
    { origin: "error", name: "TypeError", ...PLACE },
    { origin: "rejection", name: "TypeError", ...PLACE },
  ]);

  engine.received = [];
  // Le moteur refuse par une phrase ; le navigateur, par une `DOMException`.
  rejected("Pas de réseau. Réessayez.");
  rejected(undefined);
  rejected(new DOMException("micro refusé", "NotAllowedError"));
  // « ResizeObserver loop… » : un avertissement, sans erreur.
  window.dispatchEvent(new ErrorEvent("error", { message: "ResizeObserver loop" }));
  expect(engine.received).toEqual([]);
});

it("un fichier illisible n’a pas de pile : l’événement dit lequel", () => {
  const error = failure("", "Unexpected token", SyntaxError);
  const filename = "tauri://localhost/assets/MobileApp-x_1.js";
  window.dispatchEvent(new ErrorEvent("error", { error, filename, lineno: 1, colno: 9 }));
  expect(engine.received).toEqual([{ origin: "error", name: "SyntaxError", file: "MobileApp-x_1.js", line: 1, column: 9 }]);
});

it("la même erreur, répétée, ne part qu’une fois toutes les dix secondes", () => {
  for (let i = 0; i < 5; i++) rejected(webkit);
  expect(engine.received).toHaveLength(1);
  vi.setSystemTime(Date.now() + 10_000);
  rejected(webkit);
  expect(engine.received).toHaveLength(2);
});

it("une zone qui ne s’affiche pas : le rapport ne contient pas le texte du message affiché", async () => {
  function Broken(): never {
    throw Object.assign(new Error(SECRET), { stack: webkit.stack });
  }
  const root = createRoot(document.body.appendChild(document.createElement("div")), { onCaughtError });
  await act(async () =>
    root.render(
      <Protection subject="Cette conversation">
        <p>{SECRET}</p>
        <Broken />
      </Protection>,
    ),
  );
  expect(document.body.textContent).toContain("Cette conversation ne s’affiche pas");
  expect(engine.received).toEqual([{ origin: "render", name: "Error", ...PLACE }]);
  expect(JSON.stringify(engine.received)).not.toContain("Camille");
  await act(async () => root.unmount());
});
