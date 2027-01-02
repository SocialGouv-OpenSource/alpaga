// @vitest-environment jsdom
//
// Citer une personne absente du canal (#1824) : ce que la démo ne montre pas d’elle-même, comme
// l’absence de droit d’inviter, un canal fermé aux externes ou un refus de Tchap. Données fictives.

import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { MentionRef } from "../lib/mentions";
import { enterDemo, getState, loadMentionable, setState } from "../lib/store";
import type { Member, Members, Person } from "../lib/types";
import { AbsentNotice, citedPeople } from "./AbsentNotice";
import { useMentionOptions } from "./Mentions";

const faux = vi.hoisted(() => {
  // jsdom ne l’a pas ; le thème la lit dès son chargement.
  window.matchMedia = ((query: string) => ({ matches: false, media: query, addEventListener: () => {} })) as unknown as typeof window.matchMedia;
  return { droits: {} as Record<string, unknown>, refus: false, invites: [] as unknown[], entres: [] as unknown[], illisible: false, attente: 0 };
});

vi.mock("../lib/demo", async (original) => {
  const demo = await original<typeof import("../lib/demo")>();
  return {
    ...demo,
    createDemoBackend: () => {
      const backend = demo.createDemoBackend();
      const { members } = backend;
      // Les invités à part : ceux de la démo resteraient d’un essai à l’autre.
      backend.members = async (salon) => {
        if (faux.illisible) throw new Error("Membres illisibles.");
        const info = await members(salon);
        return { ...info, members: [...info.members, ...(faux.entres as Member[])], ...(faux.droits as Partial<Members>) };
      };
      backend.invite = async (salon, p: Person) => {
        faux.invites.push([salon, p]);
        if (faux.attente) await new Promise((ok) => window.setTimeout(ok, faux.attente));
        if (faux.refus) throw new Error("Tchap a refusé l’invitation.");
        faux.entres.push({ ...p, role: "member", invited: true, canChangeRole: false, canRemove: false });
      };
      return backend;
    },
  };
});

const NADIA: MentionRef = { label: "@Nadia Haddad", userId: "@nh:demo" };
const KARIM: MentionRef = { label: "@Karim Benali", userId: "@kb:demo" };
const PAUL: MentionRef = { label: "@Paul Durand", userId: "@paul.durand:externe.demo" };
const SALON = "general";

describe("citer une personne absente du canal (#1824)", () => {
  let container: HTMLDivElement;
  let root: Root;
  const rendu = vi.fn();

  const attendre = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms));
  const avis = () => [...container.querySelectorAll(".composer-absent .grow")].map((l) => l.textContent?.replace(/[\u2066-\u2069]/g, ""));
  const bouton = () => container.querySelector("button");
  const montrer = async (text: string, refs: MentionRef[], roomId = SALON) => {
    await act(async () => root.render(<AbsentNotice roomId={roomId} text={text} refs={refs} onInvited={rendu} />));
    await attendre(1_000);
  };

  beforeEach(async () => {
    (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
    vi.useFakeTimers();
    Object.assign(faux, { droits: {}, refus: false, invites: [], entres: [], illisible: false, attente: 0 });
    rendu.mockClear();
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

  it("ne compte que les personnes que le texte cite encore, et pas celles d’une commande", () => {
    expect(citedPeople("Merci @Nadia Haddad", [NADIA, KARIM])).toEqual([{ userId: "@nh:demo", name: "Nadia Haddad" }]);
    expect(citedPeople("Merci Nadia", [NADIA])).toEqual([]);
    expect(citedPeople("`@Nadia Haddad`", [NADIA])).toEqual([]);
    expect(citedPeople("/invite @Nadia Haddad", [NADIA])).toEqual([]);
    expect(citedPeople("/msg @Nadia Haddad bonjour", [NADIA])).toEqual([]);
    expect(citedPeople("/me remercie @Nadia Haddad", [NADIA])).toHaveLength(1);
  });

  it("un brouillon repris le dit, à l’écran et au lecteur d’écran ; un membre, non", async () => {
    await montrer("Merci @Nadia Haddad et @Karim Benali", [NADIA, KARIM]);
    expect(avis()).toEqual(["Nadia Haddad n’est pas dans ce canal et ne recevra pas de notification."]);
    expect(getState().spoken).toBe("Nadia Haddad n’est pas dans ce canal et ne recevra pas de notification.");
    expect(faux.invites).toEqual([]);
    await montrer("Merci @Karim Benali", [NADIA, KARIM]);
    expect(avis()).toEqual([]);
  });

  it("rien dans une conversation privée", async () => {
    await montrer("Merci @Nadia Haddad", [NADIA], "dm-kb");
    expect(avis()).toEqual([]);
  });

  it("« Inviter » invite d’un clic, une seule fois, puis l’avis s’en va", async () => {
    await montrer("Merci @Nadia Haddad", [NADIA]);
    expect(bouton()?.getAttribute("aria-label")).toBe("Inviter Nadia Haddad dans ce canal");
    await act(async () => {
      bouton()?.click();
      bouton()?.click();
    });
    await attendre(1_000);
    expect(faux.invites).toEqual([
      [SALON, { userId: "@nh:demo", name: "Nadia Haddad", avatar: null, email: null, external: false }],
    ]);
    expect(avis()).toEqual([]);
    expect(getState().toast).toBe("Invitation envoyée à Nadia Haddad.");
  });

  it("le focus revient à la saisie si le bouton l’avait encore, pas s’il est parti ailleurs", async () => {
    const ailleurs = document.createElement("input");
    container.after(ailleurs);
    faux.attente = 400;
    await montrer("Merci @Nadia Haddad", [NADIA]);
    bouton()?.focus();
    await act(async () => bouton()?.click());
    ailleurs.focus();
    await attendre(1_000);
    expect(avis()).toEqual([]);
    expect(rendu).not.toHaveBeenCalled();
    expect(document.activeElement).toBe(ailleurs);
    ailleurs.remove();

    faux.droits = { externalAllowed: true };
    await act(async () => setState((s) => ({ membersVersion: s.membersVersion + 1 })));
    await montrer("Merci @Paul Durand", [PAUL]);
    bouton()?.focus();
    await act(async () => bouton()?.click());
    await attendre(1_000);
    expect(avis()).toEqual([]);
    expect(rendu).toHaveBeenCalledOnce();
  });

  it("au retour sur un brouillon, une personne entrée depuis n’est pas dite absente", async () => {
    await montrer("Merci @Nadia Haddad", [NADIA]);
    expect(avis()).toHaveLength(1);
    await act(async () => root.render(null));
    faux.entres = [{ userId: "@nh:demo", name: "Nadia Haddad", avatar: null, role: "member", invited: false, external: false, canChangeRole: false, canRemove: false }];
    await act(async () => setState((s) => ({ membersVersion: s.membersVersion + 1, spoken: null })));
    // Les membres d’avant sont encore là : rien ne se dit tant qu’ils ne sont pas relus.
    await act(async () => root.render(<AbsentNotice roomId={SALON} text="Merci @Nadia Haddad" refs={[NADIA]} onInvited={rendu} />));
    expect(avis()).toEqual([]);
    await attendre(1_000);
    expect(avis()).toEqual([]);
    expect(getState().spoken).toBeNull();
  });

  it("des membres illisibles se relisent d’eux-mêmes, et l’avis arrive", async () => {
    faux.illisible = true;
    await montrer("Merci @Nadia Haddad", [NADIA]);
    expect(avis()).toEqual([]);
    faux.illisible = false;
    await attendre(6_000);
    expect(avis()).toHaveLength(1);
  });

  it("un refus de Tchap se lit, et l’on peut réessayer", async () => {
    faux.refus = true;
    await montrer("Merci @Nadia Haddad", [NADIA]);
    await act(async () => bouton()?.click());
    await attendre(1_000);
    expect(container.querySelector("[role=alert]")?.textContent).toBe("Tchap a refusé l’invitation.");
    expect(bouton()?.textContent).toBe("Inviter");
    expect(rendu).not.toHaveBeenCalled();
  });

  it("sans le droit d’inviter, l’avis seul", async () => {
    faux.droits = { canInvite: false };
    await montrer("Merci @Nadia Haddad", [NADIA]);
    expect(avis()).toHaveLength(1);
    expect(bouton()).toBeNull();
  });

  it("une personne externe ne s’invite que dans un canal ouvert aux externes", async () => {
    await montrer("Merci @Paul Durand", [PAUL]);
    expect(avis()).toEqual([
      "Paul Durand n’est pas dans ce canal et ne recevra pas de notification. Ce canal est fermé aux externes.",
    ]);
    expect(bouton()).toBeNull();
  });

  it("une personne externe s’invite dans un canal ouvert aux externes", async () => {
    faux.droits = { externalAllowed: true };
    await montrer("Merci @Paul Durand", [PAUL]);
    await act(async () => bouton()?.click());
    // La relecture des membres finit ici : sinon elle bloquerait celle de l’essai suivant.
    await attendre(1_000);
    expect(faux.invites).toEqual([[SALON, expect.objectContaining({ userId: PAUL.userId, external: true })]]);
  });

  it("la liste met les absents en dernier, à partir de deux lettres, une fois les membres lus", async () => {
    let options: ReturnType<typeof useMentionOptions>["options"] = [];
    const Liste = ({ roomId, query }: { roomId: string; query: string }) => {
      options = useMentionOptions(roomId, query).options;
      return null;
    };
    const proposer = async (query: string, roomId = SALON) => {
      await act(async () => root.render(<Liste roomId={roomId} query={query} />));
      await attendre(1_000);
      return options.map((o) => (o.kind === "room" ? "@room" : `${o.name}${o.absent ? " (absent)" : ""}`));
    };
    // Les membres ne sont pas lus : rien ne dit qui est absent, et la liste propose qui a écrit.
    expect(await proposer("nad")).not.toContain("Nadia Haddad (absent)");
    await act(async () => void loadMentionable(SALON));
    await attendre(1_000);
    expect(await proposer("nad")).toEqual(["Nadia Haddad (absent)"]);
    expect(await proposer("n")).not.toContain("Nadia Haddad (absent)");
    expect(await proposer("")).not.toContain("Nadia Haddad (absent)");
    expect(await proposer("kar")).toEqual(["Karim Benali"]);
    await act(async () => void loadMentionable("dm-kb"));
    await attendre(1_000);
    expect(await proposer("nad", "dm-kb")).toEqual([]);
  });
});
