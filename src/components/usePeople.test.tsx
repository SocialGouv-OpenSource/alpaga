// @vitest-environment jsdom
//
// Recherches de personnes (#1582) : ce que la démo des essais dans les navigateurs ne sait pas
// produire : un annuaire qui ignore une personne connue, qui répond tard ou en panne, des membres
// lus après la frappe, une personne ignorée. Données fictives uniquement.

import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { enterDemo, getState, loadKnownPeople, onSession, openModal, setUserIgnored } from "../lib/store";
import type { Person } from "../lib/types";
import { InviteDialog, NewMessageDialog, QuickSwitcher } from "./Dialogs";

const faux = vi.hoisted(() => {
  // jsdom ne l’a pas ; le thème la lit dès son chargement.
  window.matchMedia = ((query: string) => ({ matches: false, media: query, addEventListener: () => {} })) as unknown as typeof window.matchMedia;
  return {
    annuaire: [] as unknown[],
    panne: false,
    attenteMembres: 0,
    membres: [] as unknown[],
    lectures: 0,
    recherches: 0,
  };
});

vi.mock("../lib/demo", async (original) => {
  const demo = await original<typeof import("../lib/demo")>();
  const pause = (ms: number) => new Promise((ok) => window.setTimeout(ok, ms));
  return {
    ...demo,
    createDemoBackend: () => {
      const backend = demo.createDemoBackend();
      backend.searchPeople = async () => {
        faux.recherches++;
        await pause(300);
        if (faux.panne) throw new Error("L’annuaire ne répond pas.");
        return faux.annuaire as Person[];
      };
      backend.knownPeople = async () => {
        faux.lectures++;
        await pause(faux.attenteMembres);
        return [...(faux.membres as Person[])];
      };
      return backend;
    },
  };
});

const personne = (id: string, name: string): Person => ({ userId: `@${id}:demo`, name, avatar: null, email: null, external: false });
const ZOE = personne("zoe", "Zoé Martin");
const ALAIN = personne("alain", "Alain Martin");
const ALAIN_BIS = personne("alain2", "Alain Martin");
const YVES = personne("yves", "Yves Martin");

describe("recherches de personnes", () => {
  let container: HTMLDivElement;
  let root: Root;

  const attendre = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms));
  const lignes = () => [...container.querySelectorAll(".browse-row .full-text:first-child")].map((l) => l.textContent?.replace(/[\u2066-\u2069]/g, ""));
  const titres = () => [...container.querySelectorAll(".browse-label")].map((t) => t.textContent);
  const taper = (texte: string) =>
    act(async () => {
      const champ = container.querySelector("input")!;
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(champ, texte);
      champ.dispatchEvent(new Event("input", { bubbles: true }));
    });
  const ouvrir = async (fenetre: React.ReactNode) => {
    await act(async () => root.render(fenetre));
    await attendre(1_000);
  };

  beforeEach(async () => {
    (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
    Element.prototype.scrollIntoView ??= () => {};
    vi.useFakeTimers();
    Object.assign(faux, { annuaire: [], panne: false, attenteMembres: 0, membres: [ZOE, ALAIN], lectures: 0, recherches: 0 });
    container = document.createElement("div");
    document.body.append(container);
    root = createRoot(container);
    await act(async () => {
      const demo = enterDemo();
      await vi.advanceTimersByTimeAsync(2_000);
      await demo;
    });
  });

  afterEach(async () => {
    await act(async () => root.unmount());
    container.remove();
    vi.useRealTimers();
  });

  it("une personne connue s’affiche avant l’annuaire, même s’il ne la rend pas, puis l’annuaire dessous", async () => {
    faux.annuaire = [YVES, ALAIN];
    await ouvrir(<NewMessageDialog />);
    await taper("martin");
    expect(faux.recherches).toBe(0);
    // La conversation privée ne répond pas à « martin » : les membres de l’équipe, par nom.
    expect(lignes()).toEqual(["Alain Martin", "Zoé Martin"]);
    expect(titres()).toEqual(["Personnes que vous connaissez"]);
    expect(getState().spoken).toBeNull();
    await attendre(700);
    expect(lignes()).toEqual(["Alain Martin", "Zoé Martin", "Yves Martin"]);
    expect(titres()).toEqual(["Personnes que vous connaissez", "Annuaire Tchap"]);
    expect(getState().spoken).toBe("3 personnes trouvées");
  });

  it("des homonymes restent tous les deux ; sans personne connue, aucun titre", async () => {
    faux.membres = [ALAIN];
    faux.annuaire = [ALAIN_BIS, ALAIN];
    await ouvrir(<NewMessageDialog />);
    await taper("alain");
    await attendre(700);
    expect(lignes()).toEqual(["Alain Martin", "Alain Martin"]);
    faux.annuaire = [YVES];
    await taper("yves");
    await attendre(700);
    expect(lignes()).toEqual(["Yves Martin"]);
    expect(titres()).toEqual([]);
  });

  it("annuaire en panne : l’erreur se dit, les personnes connues restent", async () => {
    faux.panne = true;
    await ouvrir(<NewMessageDialog />);
    await taper("martin");
    await attendre(700);
    expect(lignes()).toEqual(["Alain Martin", "Zoé Martin"]);
    expect(container.querySelector('[role="alert"]')?.textContent).toContain("L’annuaire ne répond pas.");
  });

  it("des membres lus après la réponse de l’annuaire n’entrent qu’à la frappe suivante", async () => {
    faux.attenteMembres = 5_000;
    faux.annuaire = [YVES];
    await act(async () => root.render(<NewMessageDialog />));
    await taper("martin");
    await attendre(1_000);
    expect(lignes()).toEqual(["Yves Martin"]);
    await attendre(5_000);
    expect(lignes()).toEqual(["Yves Martin"]);
    await taper("marti");
    expect(lignes()).toEqual(["Alain Martin", "Zoé Martin", "Yves Martin"]);
  });

  it("une personne ignorée n’est pas proposée parmi les connues, mais l’annuaire la trouve", async () => {
    faux.annuaire = [ZOE];
    await setUserIgnored("@zoe:demo", "Zoé Martin", true);
    await setUserIgnored("@kb:demo", "Karim Benali", true);
    await ouvrir(<NewMessageDialog />);
    expect(lignes()).not.toContain("Karim Benali");
    expect(lignes()).toContain("Marie Lefèvre");
    await taper("martin");
    expect(lignes()).toEqual(["Alain Martin"]);
    await attendre(700);
    expect(lignes()).toEqual(["Alain Martin", "Zoé Martin"]);
    expect(titres()).toEqual(["Personnes que vous connaissez", "Annuaire Tchap"]);
  });

  it("« Inviter » propose, sans rien taper, les personnes connues qui ne sont pas dans le canal", async () => {
    // Julie est déjà dans #général.
    faux.membres = [ZOE, personne("jm", "Julie Moreau"), { ...ALAIN, external: true }];
    openModal("invite");
    await ouvrir(<InviteDialog />);
    // Nadia : une conversation privée. Alain, externe, ne peut pas entrer dans ce canal fermé.
    expect(lignes()).toEqual(["Nadia Haddad", "Zoé Martin"]);
    expect(faux.recherches).toBe(0);
    const inviter = [...container.querySelectorAll("button")].filter((b) => b.textContent === "Inviter");
    await act(async () => inviter[0].click());
    await attendre(1_000);
    // Invitée, elle garde sa place.
    expect(lignes()).toEqual(["Nadia Haddad", "Zoé Martin"]);
    expect(container.textContent).toContain("Invité ✓");
  });

  it("« Inviter » : l’explication sur les externes ne passe pas au-dessus des personnes déjà affichées", async () => {
    faux.annuaire = [YVES, { ...personne("eve", "Ève Martin"), external: true }];
    openModal("invite");
    await ouvrir(<InviteDialog />);
    await taper("martin");
    const ordre = () =>
      [...container.querySelectorAll(".browse-row, .browse-list .note")].map((n) =>
        n.matches(".note") ? "explication" : n.querySelector(".full-text")?.textContent?.replace(/[\u2066-\u2069]/g, ""),
      );
    expect(ordre()).toEqual(["Alain Martin", "Zoé Martin"]);
    await attendre(700);
    expect(ordre()).toEqual(["Alain Martin", "Zoé Martin", "Yves Martin", "explication", "Ève MartinEXT"]);
    expect(container.querySelectorAll(".note")).toHaveLength(1);
  });

  it("à la lettre suivante, l’annuaire garde ceux qui correspondent encore, à leur place", async () => {
    faux.membres = [];
    faux.annuaire = [YVES, ZOE, personne("max", "Max Marin")];
    await ouvrir(<NewMessageDialog />);
    await taper("mar");
    await attendre(700);
    // Marie : une conversation privée.
    expect(lignes()).toEqual(["Marie Lefèvre", "Yves Martin", "Zoé Martin", "Max Marin"]);
    faux.annuaire = [ALAIN, ZOE, YVES];
    await taper("mart");
    expect(lignes()).toEqual(["Yves Martin", "Zoé Martin"]);
    await attendre(700);
    expect(lignes()).toEqual(["Yves Martin", "Zoé Martin", "Alain Martin"]);
    faux.panne = true;
    await taper("marti");
    await attendre(700);
    expect(lignes()).toEqual([]);
    expect(container.querySelector('[role="alert"]')).not.toBeNull();
  });

  it("« Aller à… » : l’annuaire arrive en dernier, sans déplacer les lignes déjà là", async () => {
    faux.annuaire = [YVES, ZOE];
    await ouvrir(<QuickSwitcher />);
    await taper("martin");
    const options = () => [...container.querySelectorAll('[role="option"]')].map((o) => o.textContent);
    const avant = options();
    // Le groupe de discussion dont le nom correspond, puis les personnes connues.
    expect(avant.slice(0, 3)).toEqual(["Sophie Martin, Luc Petit", "Alain Martin", "Zoé Martin"].map((nom) => expect.stringContaining(nom)));
    await attendre(700);
    expect(options().slice(0, avant.length)).toEqual(avant);
    expect(options()).toHaveLength(avant.length + 1);
    expect(options()[avant.length]).toContain("Yves Martin");
  });

  it("les membres connus se gardent 5 minutes et s’oublient à la déconnexion, même lus en retard", async () => {
    await lireConnus();
    await lireConnus();
    expect(faux.lectures).toBe(1);
    await attendre(5 * 60_000);
    faux.attenteMembres = 1_000;
    const lecture = loadKnownPeople();
    expect(faux.lectures).toBe(2);
    await act(async () => onSession({ kind: "loggedOut", error: null } as Parameters<typeof onSession>[0]));
    await attendre(2_000);
    await lecture;
    expect(getState().knownTeams).toEqual({});
    expect(getState().ignoredKnown).toBe(false);
  });

  async function lireConnus() {
    const lecture = loadKnownPeople();
    await attendre(10);
    await lecture;
  }
});
