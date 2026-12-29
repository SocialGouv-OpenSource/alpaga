// @vitest-environment jsdom
//
// Un rôle donné ou retiré pendant la visite (#1681), à l’écran : le panneau « Membres » et la
// liste des mentions ouverte se relisent. Un droit retiré emporte les actions d’une ligne
// ouverte : elle se referme, et le focus reste dans le panneau. Données fictives uniquement.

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

/** La réponse du serveur au prochain retrait d’un membre. */
let removal: Promise<void> = Promise.resolve();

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

const channel = { id: ROOM, teamIds: [TEAM], name: "canal", kind: "team", mentions: 0, unreadThreads: [], aliases: [] };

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
        timelineOpen: async (roomId: string, threadRoot: string | null) =>
          events?.timeline({ roomId, threadRoot, items: [], atStart: true, focus: null } as never),
      } as Record<string, unknown>,
      { get: (target, name: string) => (name in target ? target[name] : async () => undefined) },
    ) as unknown as Backend,
}));

const { enterDemo, getState, openChannel, openMembers, setState } = await import("../lib/store");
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
    expect(getState().toast).toContain("retrait refusé");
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
