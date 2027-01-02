// @vitest-environment jsdom
//
// Canaux en commun (#1815) : ce que la démo des essais dans les navigateurs ne sait pas produire :
// des canaux dont l’appareil ne connaît pas les membres, un serveur lent ou muet. Données fictives.

import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { enterDemo, getState } from "../lib/store";
import type { SharedRooms } from "../lib/types";
import { SharedChannels, useSharedChannels } from "./SharedChannels";

const faux = vi.hoisted(() => {
  // jsdom ne l’a pas ; le thème la lit dès son chargement.
  window.matchMedia = ((query: string) => ({ matches: false, media: query, addEventListener: () => {} })) as unknown as typeof window.matchMedia;
  return { demandes: [] as { rooms: string[]; ask: boolean }[], repond: (() => {}) as (r: unknown) => void, refuse: () => {} };
});

vi.mock("../lib/demo", async (original) => {
  const demo = await original<typeof import("../lib/demo")>();
  return {
    ...demo,
    createDemoBackend: () => {
      const backend = demo.createDemoBackend();
      backend.sharedRooms = (_, rooms, ask) => {
        faux.demandes.push({ rooms, ask });
        return new Promise<SharedRooms>((ok, non) => {
          faux.repond = ok as (r: unknown) => void;
          faux.refuse = () => non(new Error("panne"));
        });
      };
      return backend;
    },
  };
});

function Rubrique({ userId }: { userId: string }) {
  return <SharedChannels shared={useSharedChannels(userId)} onOpen={() => {}} />;
}

describe("canaux en commun (#1815)", () => {
  let container: HTMLDivElement;
  let root: Root;
  const montre = (userId: string) => act(async () => root.render(<Rubrique userId={userId} />));
  const repond = (roomIds: string[], unsure: string[]) => act(async () => faux.repond({ roomIds, unsure }));
  const titre = () => container.querySelector("h3")!.textContent;
  const noms = () => [...container.querySelectorAll(".person-card-channel-name")].map((n) => n.textContent);
  const bouton = () => container.querySelector<HTMLButtonElement>(".btn-link");
  const canaux = () => getState().channels.filter((c) => c.kind === "team");

  beforeEach(async () => {
    (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
    faux.demandes.length = 0;
    await act(() => enterDemo());
    container = document.body.appendChild(document.createElement("div"));
    root = createRoot(container);
  });
  afterEach(() => {
    act(() => root.unmount());
    container.remove();
  });

  it("lus sur l’appareil, sans conversation privée ; les autres, au serveur, sur un clic", async () => {
    await montre("@alice:demo");
    expect(container.textContent).toContain("Recherche…");
    expect(faux.demandes).toHaveLength(1);
    expect(faux.demandes[0].ask).toBe(false);
    const prives = getState().channels.filter((c) => c.kind === "dm" || c.kind === "group" || c.invited);
    expect(prives.length).toBeGreaterThan(0);
    for (const c of prives) expect(faux.demandes[0].rooms).not.toContain(c.id);

    const [un, deux, trois] = canaux();
    await repond([un.id], [deux.id, trois.id]);
    expect(titre()).toBe("Canaux en commun (1)");
    expect(container.textContent).toContain("les membres de 2 canaux ne sont pas tous connus");

    bouton()!.focus();
    await act(async () => bouton()!.click());
    // Un second clic pendant la recherche ne demande rien de plus.
    await act(async () => bouton()!.click());
    expect(faux.demandes.slice(1)).toEqual([{ rooms: [deux.id, trois.id], ask: true }]);
    expect(noms()).toHaveLength(1);

    await repond([deux.id], []);
    expect(titre()).toBe("Canaux en commun (2)");
    expect(bouton()).toBeNull();
    expect(document.activeElement).toBe(container.querySelector("h3"));
    expect(container.querySelector('[role="status"]')!.textContent).toBe("2 canaux en commun");
  });

  it("le serveur ne répond pas : la fiche le dit, et l’on peut réessayer", async () => {
    await montre("@alice:demo");
    const [un] = canaux();
    await repond([], [un.id]);
    expect(container.textContent).toContain("Aucun connu sur cet appareil.");
    await act(async () => bouton()!.click());
    await act(async () => faux.refuse());
    expect(container.textContent).toContain("1 canal n’a pas répondu");
    expect(bouton()!.textContent).toBe("Réessayer");
  });

  it("la réponse pour une autre personne ne s’affiche pas", async () => {
    await montre("@alice:demo");
    const tardive = faux.repond;
    await montre("@bruno:demo");
    const [un] = canaux();
    await act(async () => tardive({ roomIds: [un.id], unsure: [] }));
    expect(noms()).toEqual([]);
    await repond([], []);
    expect(container.textContent).toContain("Aucun");
    expect(bouton()).toBeNull();
  });
});
