// @vitest-environment jsdom
//
// Feuille « Notifications » d'un canal, au téléphone (#500) : ce que la démo des essais
// dans les navigateurs ne sait pas produire. Le serveur refuse un niveau, deux choix se
// suivent de près. Le moteur est celui de la démo ; seul son réglage des notifications
// peut refuser. Données fictives uniquement.

import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { enterDemo, getState } from "../lib/store";
import { closeSheet, openSheet } from "./nav";
import { ActionSheet } from "./Sheets";

const serveur = vi.hoisted(() => ({ refuse: false }));

vi.mock("../lib/demo", async (original) => {
  const demo = await original<typeof import("../lib/demo")>();
  return {
    ...demo,
    createDemoBackend: () => {
      const backend = demo.createDemoBackend();
      const accepte = backend.setNotifyMode;
      // Le refus arrive après un délai, comme une réponse du serveur.
      backend.setNotifyMode = (roomId, mode) =>
        serveur.refuse
          ? new Promise((_, refuser) => window.setTimeout(() => refuser(new Error("le serveur ne répond pas")), 300))
          : accepte(roomId, mode);
      return backend;
    },
  };
});

describe("feuille « Notifications » d'un canal", () => {
  let container: HTMLDivElement;
  let root: Root;

  /** Laisse passer les délais de la démo et les rendus qui suivent. */
  const attendre = () => act(() => vi.advanceTimersByTimeAsync(2_000));
  const feuille = () => container.querySelector<HTMLElement>('[role="dialog"]');
  const bouton = (debut: string) => {
    const trouve = [...container.querySelectorAll("button")].find((b) => (b.textContent ?? "").startsWith(debut));
    if (!trouve) throw new Error(`pas de bouton « ${debut} »`);
    return trouve;
  };
  const toucher = (debut: string) => act(async () => bouton(debut).click());
  const coche = () => container.querySelector('[role="radio"][aria-checked="true"]')?.textContent;
  const annonce = () => container.querySelector('[role="status"]')?.textContent;
  const alerte = () => container.querySelector('[role="alert"]')?.textContent ?? null;
  const niveau = () => getState().channels.find((c) => c.id === "general")?.notify;

  beforeEach(async () => {
    (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
    vi.useFakeTimers();
    serveur.refuse = false;
    container = document.createElement("div");
    document.body.append(container);
    root = createRoot(container);
    await act(async () => {
      const demo = enterDemo();
      await vi.advanceTimersByTimeAsync(2_000);
      await demo;
    });
    await act(async () => root.render(<ActionSheet />));
    await act(async () => openSheet({ kind: "channel", roomId: "general" }));
    await toucher("Notifications");
    await attendre();
  });

  afterEach(() => {
    act(() => {
      closeSheet();
      root.unmount();
    });
    container.remove();
    vi.clearAllTimers();
    vi.useRealTimers();
  });

  it("refus du serveur : le niveau d'avant revient, la feuille le dit et reste ouverte", async () => {
    expect(feuille()?.getAttribute("aria-labelledby")).toBeTruthy();
    expect(coche()).toBe("Par défautMentions et mots-clés");
    serveur.refuse = true;
    await toucher("Tous les messages");
    // Aussitôt, avant la réponse : le choix est coché, rien n'est encore dit.
    expect(coche()).toBe("Tous les messages");
    await attendre();
    expect(niveau()).toBeNull();
    expect(coche()).toBe("Par défautMentions et mots-clés");
    expect(alerte()).toBe("Réglage des notifications impossible : le serveur ne répond pas");
    expect(annonce()).toBe("");
    expect(feuille()).not.toBeNull();
    expect(bouton("Fermer")).toBeTruthy();

    // Le choix suivant passe : l'erreur s'en va, le niveau est annoncé.
    serveur.refuse = false;
    await toucher("Mentions et mots-clés");
    expect(alerte()).toBeNull();
    await attendre();
    expect(niveau()).toBe("mentions");
    expect(alerte()).toBeNull();
    expect(annonce()).toBe("Notifications de #général : mentions et mots-clés");
  });

  it("deux choix de suite : seul le dernier est annoncé, sans erreur", async () => {
    await toucher("Tous les messages");
    await toucher("Aucune (sourdine)");
    await attendre();
    expect(niveau()).toBe("mute");
    expect(coche()).toBe("Aucune (sourdine)Ni notification ni non-lu");
    expect(alerte()).toBeNull();
    expect(annonce()).toBe("Notifications de #général : aucune, en sourdine");
  });

  it("la rangée du téléphone dit « Activées », et le niveau déjà coché ne renvoie rien", async () => {
    expect(bouton("Notifications de ce téléphone").textContent).toBe("Notifications de ce téléphone Activées");
    await toucher("Par défaut");
    await attendre();
    expect(annonce()).toBe("");
    expect(alerte()).toBeNull();
  });
});
