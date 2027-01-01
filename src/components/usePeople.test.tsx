// @vitest-environment jsdom
//
// Recherches de personnes (#1582) : ce que la démo des essais dans les navigateurs ne sait pas
// produire : un annuaire qui ignore une personne connue, qui répond tard ou en panne, des membres
// lus après la frappe, une personne ignorée. Données fictives uniquement.

import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { enterDemo, getState, loadKnownPeople, loadMembers, onSession, openChannel, openModal, setUserIgnored } from "../lib/store";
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
    refuses: [] as string[],
    /** Ce que répond le rangement dans les messages directs ; null : la démo. */
    rangement: null as Promise<void> | null,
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
      const invite = backend.invite;
      backend.invite = async (salon, p) => {
        if (faux.refuses.includes(p.userId ?? "")) throw new Error("Tchap a refusé l’invitation.");
        return invite(salon, p);
      };
      const markGroup = backend.markGroup;
      backend.markGroup = (salon, ids) => faux.rangement ?? markGroup(salon, ids);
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
    Object.assign(faux, { annuaire: [], panne: false, attenteMembres: 0, membres: [ZOE, ALAIN], lectures: 0, recherches: 0, refuses: [], rangement: null });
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

  describe("à plusieurs (#1777)", () => {
    const bouton = (nom: string) =>
      [...container.querySelectorAll("button")].find((b) => (b.getAttribute("aria-label") ?? b.textContent) === nom);
    const cliquer = (nom: string) => act(async () => bouton(nom)!.click());
    const nom = () => container.querySelector<HTMLInputElement>("#group-name");
    const choisies = () => [...container.querySelectorAll(".picked li")].map((l) => l.textContent?.replace(/[\u2066-\u2069]/g, ""));
    const envoyer = () =>
      act(async () => void nom()!.form!.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true })));

    it("une seule personne : rien ne change, la conversation directe s’ouvre", async () => {
      await ouvrir(<NewMessageDialog />);
      await cliquer("Ajouter Karim Benali");
      expect(nom()).toBeNull();
      const canaux = getState().channels.length;
      await cliquer("Ouvrir");
      await attendre(1_000);
      const s = getState();
      expect(s.channels.find((c) => c.id === s.channelId)?.peer).toBe("@kb:demo");
      expect(s.channels).toHaveLength(canaux);
    });

    it("deux personnes : la fenêtre le dit, propose les prénoms, puis crée le canal et invite", async () => {
      await ouvrir(<NewMessageDialog />);
      await cliquer("Ajouter Karim Benali");
      await cliquer("Ajouter Marie Lefèvre");
      expect(choisies()).toEqual(["Karim Benali", "Marie Lefèvre"]);
      expect(nom()!.value).toMatch(/^Karim, Marie et \S+$/);
      expect(container.textContent).toMatch(/canal chiffré, sur invitation, avec ces 2 personnes/);
      expect(container.querySelector(".note.warn")).toBeNull();
      const propose = nom()!.value;
      await envoyer();
      await attendre(3_000);
      const cree = getState().channels.find((c) => c.name === propose)!;
      expect(cree).toMatchObject({ kind: "group", encrypted: true, teamIds: [], external: false });
      expect(getState().channelId).toBe(cree.id);
      const membres = (await act(async () => {
        const lus = loadMembers(cree.id);
        await vi.advanceTimersByTimeAsync(1_000);
        return lus;
      })).members;
      expect(membres.filter((m) => m.invited).map((m) => m.userId)).toEqual(["@kb:demo", "@ml:demo"]);
      expect(getState().toast ?? "").not.toContain("Le canal est créé");
    });

    it("les mêmes personnes, dans un autre ordre : la conversation se rouvre ; une de plus, c’est une autre", async () => {
      await ouvrir(<NewMessageDialog />);
      await cliquer("Ajouter Karim Benali");
      await cliquer("Ajouter Marie Lefèvre");
      await envoyer();
      await attendre(3_000);
      const { channelId, channels } = getState();
      await act(() => openChannel("general", true));
      await act(async () => root.unmount());
      root = createRoot(container);

      await ouvrir(<NewMessageDialog />);
      await cliquer("Ajouter Marie Lefèvre");
      await cliquer("Ajouter Karim Benali");
      await attendre(0);
      expect(nom()).toBeNull();
      expect(container.textContent).toMatch(/déjà une conversation avec exactement ces 2 personnes/);
      await cliquer("Ajouter Nadia Haddad");
      await attendre(0);
      expect(nom()).not.toBeNull();
      await cliquer("Retirer Nadia Haddad");
      await attendre(0);
      await cliquer("Ouvrir la conversation");
      await attendre(1_000);
      expect(getState().channelId).toBe(channelId);
      expect(getState().channels).toHaveLength(channels.length);
    });

    it("un externe : l’ouverture définitive se dit ; un nom saisi ne change plus", async () => {
      faux.annuaire = [{ ...YVES, external: true }];
      await ouvrir(<NewMessageDialog />);
      await cliquer("Ajouter Karim Benali");
      await taper("yves");
      await attendre(700);
      await cliquer("Ajouter Yves Martin");
      // Le champ se vide et reprend le focus, pour la personne suivante.
      expect(container.querySelector<HTMLInputElement>("#message-q")!.value).toBe("");
      expect(document.activeElement?.id).toBe("message-q");
      expect(container.querySelector(".note.warn")?.textContent).toMatch(/ouvert aux externes.*Yves Martin.*définitif/);
      await act(async () => {
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(nom(), "Question budget");
        nom()!.dispatchEvent(new Event("input", { bubbles: true }));
      });
      await cliquer("Ajouter Marie Lefèvre");
      expect(nom()!.value).toBe("Question budget");
      await cliquer("Retirer Yves Martin");
      expect(container.querySelector(".note.warn")).toBeNull();
      expect(document.activeElement?.id).toBe("message-q");
    });

    it("le rangement tarde : tout le monde est invité sans l’attendre ; refusé, il se dit", async () => {
      let refuser = (_: Error) => {};
      faux.rangement = new Promise((_, non) => (refuser = non));
      await ouvrir(<NewMessageDialog />);
      await cliquer("Ajouter Karim Benali");
      await cliquer("Ajouter Marie Lefèvre");
      await envoyer();
      await attendre(3_000);
      const membres = (await act(async () => {
        const lus = loadMembers(getState().channelId!);
        await vi.advanceTimersByTimeAsync(1_000);
        return lus;
      })).members;
      expect(membres.filter((m) => m.invited).map((m) => m.userId)).toEqual(["@kb:demo", "@ml:demo"]);
      expect(getState().toast ?? "").not.toContain("rangé");
      refuser(new Error("erreur 503"));
      await attendre(0);
      expect(getState().toast).toContain("n’a pas pu être rangé");
    });

    it("une invitation refusée se dit, et le canal n’est pas créé deux fois", async () => {
      faux.refuses = ["@ml:demo"];
      await ouvrir(<NewMessageDialog />);
      await cliquer("Ajouter Karim Benali");
      await cliquer("Ajouter Marie Lefèvre");
      const propose = nom()!.value;
      await envoyer();
      await envoyer();
      await attendre(3_000);
      expect(getState().channels.filter((c) => c.name === propose)).toHaveLength(1);
      expect(getState().toast).toBe(
        "Le canal est créé, mais sans Marie Lefèvre : Tchap a refusé l’invitation. Réessayez depuis la liste des membres, par « Inviter ».",
      );
    });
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
