// @vitest-environment jsdom
// Écran de secours (#1186) : les deux échecs que la démo ne montre pas. Le reste est essayé dans
// les navigateurs (`e2e/commun/secours.spec.ts`).

import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AvailableUpdate, Backend } from "../lib/types";

const engine = vi.hoisted(() => ({
  /** Le moteur refuse d'ouvrir la session. */
  refuses: false,
  opened: 0,
  /** La recherche de mise à jour échoue. */
  offline: false,
  /** La version trouvée. */
  found: null as AvailableUpdate | null,
}));

vi.mock("../lib/links", async (original) => ({
  ...(await original<typeof import("../lib/links")>()),
  isTauri: () => true,
}));
vi.mock("../lib/tauri", () => ({
  createTauriBackend: (): Backend =>
    new Proxy(
      {
        mode: "tauri",
        updateMode: async () => "auto",
        updateCheck: async () => {
          if (engine.offline) throw new Error("hors ligne");
          return engine.found;
        },
        openAnyway: async () => {
          engine.opened++;
          if (engine.refuses) throw new Error("refusé");
        },
      } as Record<string, unknown>,
      { get: (target, name: string) => (name in target ? target[name] : async () => undefined) },
    ) as unknown as Backend,
}));

const { RescueScreen } = await import("./Rescue");
const { setState } = await import("../lib/store");

let root: Root;
const text = () => document.body.textContent?.replace(/\s+/g, " ") ?? "";
const button = (name: string) =>
  [...document.querySelectorAll("button")].find((b) => b.textContent?.includes(name)) as HTMLButtonElement;
const click = (name: string) => act(async () => button(name).click());

async function show() {
  document.body.innerHTML = "<div></div>";
  root = createRoot(document.body.firstElementChild!);
  await act(async () => root.render(<RescueScreen />));
}

describe("écran de secours (#1186)", () => {
  beforeEach(() => {
    (globalThis as Record<string, unknown>).IS_REACT_ACT_ENVIRONMENT = true;
    Object.assign(engine, { refuses: false, opened: 0, offline: false, found: null });
    setState({ update: { kind: "idle" }, updateMode: "auto" });
  });

  afterEach(async () => act(async () => root.unmount()));

  it("la recherche échoue dès l'ouverture : l'écran le dit, et le même bouton réessaie", async () => {
    engine.offline = true;
    await show();
    expect(document.querySelector('[role="alert"]')?.textContent).toContain("La recherche d’une mise à jour a échoué.");
    engine.offline = false;
    await click("Mettre à jour Alpaga");
    expect(document.querySelector('[role="alert"]')).toBeNull();
    expect(text()).toContain("Vous avez déjà la dernière version d’Alpaga.");
  });

  it("la nouvelle version demande un macOS plus récent : l'écran le dit, et ouvrir vient d'abord (#1431)", async () => {
    engine.found = { version: "9.9.0", notes: null, needs: { minimum: "14", system: "13.6" } };
    await show();
    expect(text()).toContain(
      "Alpaga 9.9.0 demande macOS 14 ou plus. Ce Mac est sous macOS 13.6. Mettez macOS à jour pour recevoir cette version.",
    );
    expect(button("Ouvrir quand même").className).toContain("btn-primary");
  });

  it("« Ouvrir quand même » refusé : l'écran le dit et laisse réessayer", async () => {
    engine.refuses = true;
    await show();
    await click("Ouvrir quand même");
    expect(document.querySelector('[role="alert"]')?.textContent).toContain("Alpaga n’a pas pu s’ouvrir.");
    engine.refuses = false;
    await click("Ouvrir quand même");
    expect(document.querySelector('[role="alert"]')).toBeNull();
    // Un clic de plus pendant l'ouverture ne la relance pas.
    await click("Ouverture…");
    expect(engine.opened).toBe(2);
  });
});
