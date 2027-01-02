// @vitest-environment jsdom
//
// Un rôle donné ou retiré pendant la visite (#1681), à l’écran : le panneau « Membres » et la
// liste des mentions ouverte se relisent. Un droit retiré emporte les actions d’une ligne
// ouverte : elle se referme, et le focus reste dans le panneau. Un refus du serveur qui arrive
// après la fermeture de la ligne, du panneau ou un filtre se lit en bandeau (#1688). Données
// fictives uniquement.

import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Backend, BackendEvents, Channel, Member, MemberRole, Members } from "../lib/types";

vi.hoisted(() => {
  window.matchMedia = (query: string) =>
    ({ matches: false, media: query, addEventListener() {}, removeEventListener() {} }) as unknown as MediaQueryList;
  Object.defineProperty(HTMLElement.prototype, "scrollHeight", { get: () => 10_000 });
  Element.prototype.scrollIntoView = () => {};
});

const ROOM = "!canal:exemple.org";
const TEAM = "!equipe:exemple.org";
const ME = "@moi:exemple.org";
const ADMIN = "@chef:exemple.org";
const BOB = "@bob:exemple.org";

let events: BackendEvents | null = null;
/** Le rôle de chacun, tel que le serveur le dit. */
let roles: Record<string, MemberRole> = {};

/** La réponse du serveur au prochain retrait d’un membre, ou au prochain changement de rôle. */
let removal: Promise<void> = Promise.resolve();
let roleChange: Promise<void> = Promise.resolve();

const RANK = { member: 0, moderator: 1, admin: 2 };

/** Ce que le moteur rend : seul un rang plus haut que l’autre donne des actions sur lui. */
function members(): Members {
  const mine = RANK[roles[ME]];
  const list = Object.entries(roles).map(
    ([userId, role]): Member => ({
      userId,
      name: userId.slice(1, userId.indexOf(":")),
      avatar: null,
      role,
      invited: false,
      external: false,
      canChangeRole: userId !== ME && mine === RANK.admin && RANK[role] < mine,
      canRemove: userId !== ME && mine >= RANK.moderator && RANK[role] < mine,
    }),
  );
  return {
    members: list,
    canInvite: mine >= RANK.moderator,
    externalAllowed: false,
    direct: false,
    canOpenToExternals: false,
    myRole: roles[ME],
    canMentionRoom: mine >= RANK.moderator,
  };
}

const channel = { id: ROOM, teamIds: [TEAM], name: "canal", kind: "team", topic: "", mentions: 0, unreadThreads: [], aliases: [] };

vi.mock("../lib/demo", () => ({
  createDemoBackend: (): Backend =>
    new Proxy(
      {
        mode: "demo",
        on: async (next: BackendEvents) => {
          events = next;
          return () => {};
        },
        sessionState: async () => ({ kind: "ready", userId: ME, displayName: "Moi", avatar: null, verified: true }),
        roomsSnapshot: async () => ({
          teams: [{ id: TEAM, name: "Équipe", avatar: null, order: 0 }],
          channels: [channel as unknown as Channel],
          sections: [],
          sectionOrder: [],
        }),
        threadsParticipated: async () => ({ items: [], loading: false }),
        savedMessages: async () => [],
        savedList: async () => [],
        avatarSrc: () => null,
        roomRights: async () => ({ canRedactOwn: true, canRedactOthers: false }),
        members: async () => members(),
        removeMember: () => removal,
        setRole: () => roleChange,
        timelineOpen: async (roomId: string, threadRoot: string | null) =>
          events?.timeline({ roomId, threadRoot, items: [], atStart: true, focus: null } as never),
      } as Record<string, unknown>,
      { get: (target, name: string) => (name in target ? target[name] : async () => undefined) },
    ) as unknown as Backend,
}));

const { closeRhs, enterDemo, getState, openChannel, openMembers, setState } = await import("../lib/store");
const { Main } = await import("./Main");
const { RightPanel } = await import("./RightPanel");

let container: HTMLDivElement;
let root: Root;

const wait = (ms: number) => act(async () => void (await vi.advanceTimersByTimeAsync(ms)));
/** Un administrateur change un rôle, d’un autre appareil : le moteur prévient l’interface. */
const roleChanges = async (userId: string, role: MemberRole) => {
  roles = { ...roles, [userId]: role };
  await act(async () => events?.rightsChanged(ROOM));
  await wait(50);
};
/** Un bouton par son nom, espaces insécables comprises. */
const button = (name: string) =>
  [...container.querySelectorAll("button")].find(
    (b) => (b.getAttribute("aria-label") ?? b.textContent ?? "").replace(/\u00a0/g, " ") === name,
  );
const click = (name: string) =>
  act(async () => {
    const found = button(name);
    if (!found) throw new Error(`pas de bouton « ${name} »`);
    found.focus();
    found.click();
  });
const offersRoom = () =>
  [...container.querySelectorAll(".mention-option")].some((option) => option.textContent?.includes("@room"));
const title = () => container.querySelector(".rhs-title");
const field = () => container.querySelector<HTMLTextAreaElement>(".composer textarea")!;

beforeEach(async () => {
  (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
  vi.useFakeTimers();
  roles = { [ADMIN]: "admin", [ME]: "moderator", [BOB]: "member" };
  removal = Promise.resolve();
  roleChange = Promise.resolve();
  container = document.createElement("div");
  document.body.append(container);
  root = createRoot(container);
  const started = enterDemo();
  await wait(3_000);
  await started;
  await act(async () =>
    root.render(
      <>
        <Main />
        <RightPanel />
      </>,
    ),
  );
  await act(async () => void openChannel(ROOM, true));
  await act(async () => openMembers("channel"));
  await wait(200);
});

afterEach(() => {
  act(() => root.unmount());
  container.remove();
  vi.clearAllTimers();
  vi.useRealTimers();
});

describe("droits du canal ouvert, à l’écran (#1681)", () => {
  it("« Membres » suit un droit retiré, puis rendu", async () => {
    expect(button("Gérer bob")).toBeDefined();
    await roleChanges(ME, "member");
    expect(button("Gérer bob")).toBeUndefined();
    await roleChanges(ME, "moderator");
    expect(button("Gérer bob")).toBeDefined();
  });

  it("la liste des mentions ouverte suit : « @room » s’en va, puis revient", async () => {
    await act(async () => {
      field().focus();
      Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value")!.set!.call(field(), "@");
      field().setSelectionRange(1, 1);
      field().dispatchEvent(new Event("input", { bubbles: true }));
    });
    await wait(50);
    expect(offersRoom()).toBe(true);
    await roleChanges(ME, "member");
    expect(offersRoom()).toBe(false);
    await roleChanges(ME, "moderator");
    expect(offersRoom()).toBe(true);
  });

  it("le droit retiré referme la ligne ouverte, et le focus va au titre du panneau", async () => {
    await click("Gérer bob");
    await click("Retirer du canal");
    expect(document.activeElement).toBe(button("Confirmer : retirer du canal"));
    await roleChanges(ME, "member");
    expect(container.querySelector(".member-actions")).toBeNull();
    expect(document.activeElement).toBe(title());
    // Le droit revient : la ligne ne se rouvre pas, encore moins sur sa confirmation.
    await roleChanges(ME, "moderator");
    expect(container.querySelector(".member-actions")).toBeNull();
  });

  it("un rôle qui change annule la confirmation en attente, sans refermer la ligne", async () => {
    await roleChanges(ME, "admin");
    await click("Gérer bob");
    await click("Nommer administrateur");
    expect(button("Confirmer : nommer administrateur")).toBeDefined();
    await roleChanges(BOB, "moderator");
    expect(button("Confirmer : nommer administrateur")).toBeUndefined();
    expect(button("Nommer administrateur")).toBeDefined();
  });

  it("son propre rôle qui change l’annule aussi ; une relecture sans changement la garde", async () => {
    await click("Gérer bob");
    await click("Retirer du canal");
    await roleChanges(ME, "moderator");
    expect(button("Confirmer : retirer du canal")).toBeDefined();
    await roleChanges(ME, "admin");
    expect(button("Confirmer : retirer du canal")).toBeUndefined();
    expect(button("Retirer du canal")).toBeDefined();
  });

  it("le serveur refuse après que la ligne s’est refermée : le refus se lit en bandeau", async () => {
    await click("Gérer bob");
    await click("Retirer du canal");
    let refuse: (reason: string) => void = () => {};
    removal = new Promise((_, reject) => (refuse = reject));
    await click("Confirmer : retirer du canal");
    await roleChanges(ME, "member");
    await act(async () => refuse("retrait refusé"));
    expect(getState().toast ?? "").toContain("retrait refusé");
    // Ligne encore ouverte : le refus s’y lit, sans bandeau.
    setState({ toast: null });
    await roleChanges(ME, "moderator");
    await click("Gérer bob");
    await click("Retirer du canal");
    removal = Promise.reject("encore refusé");
    await click("Confirmer : retirer du canal");
    expect(container.querySelector(".member-actions [role=alert]")?.textContent).toContain("encore refusé");
    expect(getState().toast).toBeNull();
  });

  it("le focus gardé ne bouge pas : dans le filtre du panneau, ni dans la zone de saisie", async () => {
    const filter = container.querySelector<HTMLInputElement>(".rhs-search input")!;
    await act(async () => filter.focus());
    await roleChanges(ME, "member");
    expect(document.activeElement).toBe(filter);
    await act(async () => field().focus());
    await roleChanges(ME, "moderator");
    expect(document.activeElement).toBe(field());
  });

  it("le focus déjà nulle part n’est pas ramené au panneau", async () => {
    await click("Gérer bob");
    await act(async () => button("Gérer bob")!.blur());
    await roleChanges(ME, "member");
    expect(document.activeElement).toBe(document.body);
  });
});

describe("un refus tardif du serveur se lit toujours (#1688)", () => {
  // Le bandeau d’un essai reste dans le magasin : un même refus y serait seulement répété.
  beforeEach(() => setState({ toast: null }));

  /** Le retrait de bob est demandé ; le serveur répondra par la fonction rendue. */
  const removing = async () => {
    let refuse: (reason: string) => void = () => {};
    removal = new Promise((_, reject) => (refuse = reject));
    await click("Gérer bob");
    await click("Retirer du canal");
    await click("Confirmer : retirer du canal");
    return (reason: string) => act(async () => refuse(reason));
  };
  const rowError = () => container.querySelector(".member-actions [role=alert]")?.textContent ?? null;

  it("ligne repliée par « ⋯ » avant la réponse : en bandeau, une seule fois", async () => {
    const refuse = await removing();
    await click("Gérer bob");
    await refuse("retrait refusé");
    expect(getState().toast ?? "").toContain("retrait refusé");
    expect(rowError()).toBeNull();
    // La ligne rouverte ne le répète pas.
    await click("Gérer bob");
    expect(rowError()).toBeNull();
    expect(getState().toast ?? "").toContain("retrait refusé");
  });

  it("panneau fermé avant la réponse : en bandeau", async () => {
    const refuse = await removing();
    await act(async () => closeRhs());
    await refuse("retrait refusé");
    expect(getState().toast ?? "").toContain("retrait refusé");
  });

  it("panneau rouvert avant la réponse : en bandeau, et la ligne neuve reste propre", async () => {
    const refuse = await removing();
    await act(async () => closeRhs());
    await act(async () => openMembers("channel"));
    await wait(200);
    expect(button("Gérer bob")).toBeDefined();
    await refuse("retrait refusé");
    expect(getState().toast ?? "").toContain("retrait refusé");
    await click("Gérer bob");
    expect(rowError()).toBeNull();
  });

  it("personne écartée par le filtre avant la réponse : en bandeau", async () => {
    const refuse = await removing();
    const input = container.querySelector<HTMLInputElement>(".rhs-search input")!;
    await act(async () => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input, "chef");
      input.dispatchEvent(new Event("input", { bubbles: true }));
    });
    expect(button("Gérer bob")).toBeUndefined();
    await refuse("retrait refusé");
    expect(getState().toast ?? "").toContain("retrait refusé");
  });

  it("ligne encore ouverte : dans la ligne, sans bandeau", async () => {
    const refuse = await removing();
    await refuse("retrait refusé");
    expect(rowError()).toContain("retrait refusé");
    expect(getState().toast).toBeNull();
  });

  it("changement de rôle refusé après la fermeture du panneau : en bandeau, même chemin", async () => {
    await roleChanges(ME, "admin");
    let refuse: (reason: string) => void = () => {};
    roleChange = new Promise((_, reject) => (refuse = reject));
    await click("Gérer bob");
    await click("Nommer modérateur");
    await act(async () => closeRhs());
    await act(async () => refuse("rôle refusé"));
    expect(getState().toast ?? "").toContain("rôle refusé");
  });
});

describe("le focus et ce qui est dit après un geste sur un membre (#1918)", () => {
  beforeEach(async () => {
    setState({ toast: null, spoken: null });
    await roleChanges(ME, "admin");
  });
  const spoken = () => (getState().spoken ?? "").replace(/\u00a0/g, " ");

  it("rôle changé : le focus revient à « ⋯ », et le rôle est dit", async () => {
    await click("Gérer bob");
    await click("Nommer modérateur");
    expect(button("Nommer modérateur")).toBeUndefined();
    expect(document.activeElement).toBe(button("Gérer bob"));
    expect(spoken()).toBe("Nouveau rôle de bob : modérateur.");
  });

  it("membre retiré, sans voisin à gérer : le focus va au titre du panneau, et le retrait est dit", async () => {
    await click("Gérer bob");
    await click("Retirer du canal");
    await click("Confirmer : retirer du canal");
    expect(document.activeElement).toBe(title());
    expect(spoken()).toBe("bob ne fait plus partie du canal.");
  });

  it("pendant la réponse, le bouton garde le focus et ne fait plus rien ; refusé, il l’a toujours", async () => {
    let refuse: (reason: string) => void = () => {};
    removal = new Promise((_, reject) => (refuse = reject));
    await click("Gérer bob");
    await click("Retirer du canal");
    await click("Confirmer : retirer du canal");
    const pressed = button("Confirmer : retirer du canal")!;
    expect(pressed.getAttribute("aria-disabled")).toBe("true");
    expect(document.activeElement).toBe(pressed);
    // Un autre bouton pressé entre-temps ne change pas ce qui est en cours.
    await click("Nommer administrateur");
    expect(button("Confirmer : nommer administrateur")).toBeUndefined();
    await act(async () => pressed.focus());
    await act(async () => refuse("retrait refusé"));
    expect(document.activeElement).toBe(pressed);
    expect(pressed.getAttribute("aria-disabled")).toBeNull();
    expect(spoken()).toBe("");
  });

  it("focus parti ailleurs, ou nulle part, avant la réponse : il ne bouge pas", async () => {
    for (const leave of [() => field().focus(), () => (document.activeElement as HTMLElement).blur()]) {
      let accept: () => void = () => {};
      roleChange = new Promise((resolve) => (accept = resolve));
      await click("Gérer bob");
      await click("Nommer modérateur");
      await act(async () => leave());
      const before = document.activeElement;
      await act(async () => accept());
      expect(document.activeElement).toBe(before);
    }
  });
});
