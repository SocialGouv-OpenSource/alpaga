// @vitest-environment jsdom
//
// Une zone qui échoue ne vide pas la fenêtre (#1694). L'app entière, en démo ; un composant de
// chaque zone est remplacé par un autre, qui échoue sur commande. Données fictives uniquement.

import { act, useSyncExternalStore, type ReactNode } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

/** Le texte de l'erreur : comme celui d'un vrai défaut, il porte le contenu d'un message. */
const SECRET = "texte du message affiché";
const broken = vi.hoisted(() => {
  const listeners = new Set<() => void>();
  return {
    now: new Set<string>(),
    set(...names: string[]) {
      this.now = new Set(names);
      listeners.forEach((l) => l());
    },
    subscribe(listener: () => void) {
      listeners.add(listener);
      return () => void listeners.delete(listener);
    },
  };
});

// jsdom n'a pas `matchMedia`, que des modules lisent dès leur chargement.
vi.hoisted(() => {
  window.matchMedia = (query: string) =>
    ({ matches: false, media: query, addEventListener() {}, removeEventListener() {} }) as unknown as MediaQueryList;
});

/** Le vrai composant, ou son échec quand `name` est en panne. */
function breakable<P extends object>(name: string, Real: (props: P) => ReactNode) {
  return function Breakable(props: P) {
    if (useSyncExternalStore(broken.subscribe, () => broken.now.has(name))) throw new Error(SECRET);
    return <Real {...props} />;
  };
}
vi.mock("./Navigation", async (original) => {
  const real = await original<typeof import("./Navigation")>();
  return { ...real, Sidebar: breakable("canaux", real.Sidebar) };
});
vi.mock("./Main", async (original) => {
  const real = await original<typeof import("./Main")>();
  return { ...real, Main: breakable("conversation", real.Main) };
});
vi.mock("./RightPanel", async (original) => {
  const real = await original<typeof import("./RightPanel")>();
  return { ...real, RightPanel: breakable("panneau", real.RightPanel) };
});
vi.mock("./LinkStatus", () => ({ LinkStatus: breakable("app", () => null) }));
vi.mock("./DigestSetup", async (original) => ({
  ...(await original<typeof import("./DigestSetup")>()),
  DigestSetupDialog: breakable("fenêtre", () => <p>fenêtre ouverte</p>),
}));

const { default: App } = await import("../App");
const { enterDemo, getState, openChannel, setState } = await import("../lib/store");

let root: Root;
let container: HTMLDivElement;
let logged: ReturnType<typeof vi.spyOn>;

const alert = () => container.querySelector('[role="alert"]')?.textContent ?? null;
const button = (name: string) => [...container.querySelectorAll("button")].find((b) => b.textContent === name)!;
const click = (name: string) => act(async () => button(name).click());
/** Met ces zones en panne, pendant qu'elles sont affichées. */
const fail = (...names: string[]) => act(async () => broken.set(...names));
/** La cause a disparu ; la zone, elle, attend « Réessayer ». */
const repaired = () => broken.set();
const list = () => container.querySelector("nav.side .srow");
const conversation = () => container.querySelector("main .msg");
const composer = () => container.querySelector<HTMLTextAreaElement>("main .composer textarea")!;

beforeEach(async () => {
  (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
  vi.useFakeTimers();
  // React écrit chaque erreur dans la console : attendu ici.
  logged = vi.spyOn(console, "error").mockImplementation(() => {});
  repaired();
  container = document.createElement("div");
  document.body.append(container);
  root = createRoot(container);
  await act(async () => {
    root.render(<App />);
    await vi.advanceTimersByTimeAsync(3_000);
  });
  await act(async () => {
    const demo = enterDemo();
    await vi.advanceTimersByTimeAsync(3_000);
    await demo;
  });
});

afterEach(() => {
  act(() => root.unmount());
  container.remove();
  logged.mockRestore();
  vi.clearAllTimers();
  vi.useRealTimers();
});

describe("une zone qui échoue (#1694)", () => {
  it("rien en panne : aucune alerte, les zones sont là", () => {
    expect(alert()).toBeNull();
    expect(list()).not.toBeNull();
    expect(conversation()).not.toBeNull();
  });

  it("la conversation : la liste reste, « Réessayer » la remet, l'erreur n'est pas montrée", async () => {
    await fail("conversation");
    expect(alert()).toContain("Cette conversation ne s’affiche pas");
    expect(list()).not.toBeNull();
    expect(container.querySelectorAll("main")).toHaveLength(1);
    expect(document.body.textContent).not.toContain(SECRET);
    repaired();
    await click("Réessayer");
    expect(alert()).toBeNull();
    expect(conversation()).not.toBeNull();
  });

  it("la liste des canaux : la conversation reste, « Réessayer » la remet", async () => {
    await fail("canaux");
    expect(alert()).toContain("La liste des canaux ne s’affiche pas");
    expect(conversation()).not.toBeNull();
    repaired();
    await click("Réessayer");
    expect(list()).not.toBeNull();
  });

  it("le panneau : il se ferme, et le suivant s'ouvre", async () => {
    await act(async () => setState({ rhs: { kind: "saved" } }));
    await fail("panneau");
    expect(alert()).toContain("Ce panneau ne s’affiche pas");
    expect(conversation()).not.toBeNull();
    repaired();
    await click("Fermer le panneau");
    expect(container.querySelector(".rhs")).toBeNull();
    await act(async () => setState({ rhs: { kind: "drafts" } }));
    expect(container.querySelector(".rhs-title")?.textContent).toBe("Brouillons");
  });

  it("une fenêtre : une autre le dit à sa place, et se ferme", async () => {
    await act(async () => setState({ modal: "digest" }));
    expect(container.textContent).toContain("fenêtre ouverte");
    await fail("fenêtre");
    expect(container.querySelector('[role="dialog"] [role="alert"]')?.textContent).toContain("Cette fenêtre ne s’affiche pas");
    expect(conversation()).not.toBeNull();
    await click("Fermer");
    expect(container.querySelector('[role="dialog"]')).toBeNull();
    expect(getState().modal).toBeNull();
  });

  it("l'app : une phrase, et « Réessayer » la remet sans refaire le démarrage", async () => {
    await fail("app");
    expect(alert()).toContain("Alpaga ne s’affiche pas");
    expect(list()).toBeNull();
    repaired();
    const session = getState().session;
    await click("Réessayer");
    expect(list()).not.toBeNull();
    expect(getState().session).toBe(session);
    expect(getState().mode).toBe("demo");
  });

  it("encore en panne après « Réessayer » : la phrase change, l'alerte réapparaît, le focus reste", async () => {
    await fail("conversation");
    const first = container.querySelector('[role="alert"]');
    button("Réessayer").focus();
    await click("Réessayer");
    expect(alert()).toContain("Cette conversation ne s’affiche toujours pas");
    expect(container.querySelector('[role="alert"]')).not.toBe(first);
    expect(document.activeElement).toBe(button("Réessayer"));
  });

  it("le focus passe de la zone perdue à « Réessayer », puis revient dans la zone", async () => {
    composer().focus();
    await fail("conversation");
    expect(document.activeElement).toBe(button("Réessayer"));
    repaired();
    await click("Réessayer");
    expect(document.activeElement).toBe(composer());
  });

  it("le focus ailleurs n'est pas pris par une zone qui échoue", async () => {
    composer().focus();
    await fail("canaux");
    expect(document.activeElement).toBe(composer());
  });

  it("ouvrir un autre canal remet la conversation", async () => {
    await fail("conversation");
    repaired();
    const other = getState().channels.find((c) => c.id !== getState().channelId && !c.invited)!;
    await act(async () => {
      void openChannel(other.id);
      await vi.advanceTimersByTimeAsync(1_000);
    });
    expect(alert()).toBeNull();
    expect(container.querySelector("main .composer")).not.toBeNull();
  });
});
