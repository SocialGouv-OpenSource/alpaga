// @vitest-environment jsdom
//
// Feuille « Notifications » d'un canal, au téléphone (#500) : ce que la démo des essais
// dans les navigateurs ne sait pas produire d'un essai à l'autre : le serveur refuse un
// réglage puis accepte le suivant, deux choix se suivent de près. Le moteur est celui de la
// démo ; seuls ses réglages des notifications peuvent refuser. Données fictives uniquement.

import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { enterDemo, getState } from "../lib/store";
import { closeSheet, openSheet } from "./nav";
import { ActionSheet } from "./Sheets";

const serveur = vi.hoisted(() => ({ refuse: false, perdRoom: false }));

vi.mock("../lib/demo", async (original) => {
  const demo = await original<typeof import("../lib/demo")>();
  return {
    ...demo,
    createDemoBackend: () => {
      const backend = demo.createDemoBackend();
      const accepte = backend.setNotifyMode;
      // Le refus arrive après un délai, comme une réponse du serveur.
      const refus = () =>
        new Promise<never>((_, refuser) => window.setTimeout(() => refuser(new Error("le serveur ne répond pas.")), 300));
      const accepteRoom = backend.setRoomMentionIgnored;
      backend.setNotifyMode = async (roomId, mode) => {
        if (serveur.refuse) return refus();
        await accepte(roomId, mode);
        if (serveur.perdRoom) await accepteRoom(roomId, false);
        return !serveur.perdRoom;
      };
      backend.setRoomMentionIgnored = (roomId, ignored) => (serveur.refuse ? refus() : accepteRoom(roomId, ignored));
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
  const alertes = () => [...container.querySelectorAll('[role="alert"]')].map((a) => a.textContent);
  const canal = () => getState().channels.find((c) => c.id === "general");
  const niveau = () => canal()?.notify;
  const interrupteur = () => bouton("Ignorer les mentions @room");

  beforeEach(async () => {
    (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
    vi.useFakeTimers();
    serveur.refuse = false;
    serveur.perdRoom = false;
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
    // Les mots du bureau, et un seul énoncé : le magasin n'envoie pas son message bref.
    expect(alerte()).toBe(
      "Réglage des notifications impossible : le serveur ne répond pas. Votre choix précédent est conservé.",
    );
    expect(getState().toast).toBeNull();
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

  it("ignorer @room : l'interrupteur s'allume, c'est annoncé, puis il s'éteint", async () => {
    expect(interrupteur().getAttribute("role")).toBe("switch");
    expect(interrupteur().getAttribute("aria-checked")).toBe("false");
    expect(interrupteur().textContent).toBe("Ignorer les mentions @roomLes mentions de votre nom restent");
    await toucher("Ignorer les mentions @room");
    expect(interrupteur().getAttribute("aria-checked")).toBe("true");
    await attendre();
    expect(canal()?.ignoreRoomMention).toBe(true);
    expect(annonce()).toBe("Notifications de #général : mentions de tout le canal ignorées");
    await toucher("Ignorer les mentions @room");
    await attendre();
    expect(canal()?.ignoreRoomMention).toBe(false);
    expect(interrupteur().getAttribute("aria-checked")).toBe("false");
    expect(annonce()).toBe("Notifications de #général : mentions de tout le canal rétablies");
    expect(alerte()).toBeNull();
  });

  it("ignorer @room, refus du serveur : l'interrupteur revient et la feuille le dit", async () => {
    serveur.refuse = true;
    await toucher("Ignorer les mentions @room");
    expect(interrupteur().getAttribute("aria-checked")).toBe("true");
    await attendre();
    expect(canal()?.ignoreRoomMention ?? false).toBe(false);
    expect(interrupteur().getAttribute("aria-checked")).toBe("false");
    expect(alerte()).toBe("Réglage de @room impossible : le serveur ne répond pas. Votre choix précédent est conservé.");
    expect(getState().toast).toBeNull();
    expect(annonce()).toBe("");
  });

  it("niveau enregistré sans le réglage de @room (#1194) : la feuille le dit, l'interrupteur s'éteint", async () => {
    await toucher("Ignorer les mentions @room");
    // Aussitôt après : le choix de @room attend encore d'être rapporté par la synchronisation.
    await act(() => vi.advanceTimersByTimeAsync(400));
    serveur.perdRoom = true;
    await toucher("Tous les messages");
    await act(() => vi.advanceTimersByTimeAsync(1_000));
    expect(coche()).toBe("Tous les messages");
    expect(interrupteur().getAttribute("aria-checked")).toBe("false");
    // Pas de « choix précédent conservé » : le niveau, lui, a bien changé.
    expect(alertes()).toEqual([
      "Le niveau est enregistré, mais Tchap n’a pas gardé le réglage qui ignore @room. Vérifiez-le dans les notifications du canal.",
    ]);
    expect(annonce()).toBe("");
    expect(getState().toast).toBeNull();
    await attendre();
    expect(canal()).toMatchObject({ notify: "all", ignoreRoomMention: false });

    // Rallumé, il tient, et l'erreur s'en va.
    serveur.perdRoom = false;
    await toucher("Ignorer les mentions @room");
    await attendre();
    expect(canal()?.ignoreRoomMention).toBe(true);
    expect(alertes()).toEqual([]);
  });

  it("en sourdine : l'interrupteur est sans objet, le dit, et ne règle rien", async () => {
    await toucher("Ignorer les mentions @room");
    await attendre();
    expect(canal()?.ignoreRoomMention).toBe(true);
    await toucher("Aucune (sourdine)");
    await attendre();
    // Le réglage de @room ne survit pas à une sourdine.
    expect(canal()).toMatchObject({ notify: "mute", ignoreRoomMention: false });
    expect(interrupteur().getAttribute("aria-disabled")).toBe("true");
    expect(interrupteur().getAttribute("aria-checked")).toBe("false");
    expect(interrupteur().disabled).toBe(false);
    expect(interrupteur().textContent).toBe("Ignorer les mentions @roomSans objet : le canal est en sourdine");
    await toucher("Ignorer les mentions @room");
    await attendre();
    expect(canal()?.ignoreRoomMention).toBe(false);
    expect(alerte()).toBeNull();
    expect(annonce()).toBe("Notifications de #général : aucune, en sourdine");
    // De retour à un niveau qui prévient, il se règle de nouveau.
    await toucher("Tous les messages");
    await attendre();
    expect(interrupteur().getAttribute("aria-disabled")).toBeNull();
  });

  // Deux réglages différents se suivent avant la réponse de Tchap : chacun garde son refus.
  const REFUS_NIVEAU =
    "Réglage des notifications impossible : le serveur ne répond pas. Votre choix précédent est conservé.";
  const REFUS_ROOM = "Réglage de @room impossible : le serveur ne répond pas. Votre choix précédent est conservé.";

  it("niveau refusé, @room touché avant la réponse : le refus du niveau s'affiche quand même", async () => {
    serveur.refuse = true;
    await toucher("Tous les messages");
    // Tchap n'a pas encore répondu ; l'interrupteur, lui, sera accepté.
    serveur.refuse = false;
    await toucher("Ignorer les mentions @room");
    await attendre();
    expect(niveau()).toBeNull();
    expect(coche()).toBe("Par défautMentions et mots-clés");
    expect(canal()?.ignoreRoomMention).toBe(true);
    expect(alertes()).toEqual([REFUS_NIVEAU]);
    expect(annonce()).toBe("Notifications de #général : mentions de tout le canal ignorées");
    expect(getState().toast).toBeNull();
  });

  it("@room refusé, niveau choisi avant la réponse : le refus de @room s'affiche quand même", async () => {
    serveur.refuse = true;
    await toucher("Ignorer les mentions @room");
    serveur.refuse = false;
    await toucher("Tous les messages");
    await attendre();
    expect(canal()?.ignoreRoomMention ?? false).toBe(false);
    expect(interrupteur().getAttribute("aria-checked")).toBe("false");
    expect(niveau()).toBe("all");
    expect(alertes()).toEqual([REFUS_ROOM]);
    expect(annonce()).toBe("Notifications de #général : tous les messages");
  });

  it("niveau et @room refusés l'un après l'autre : les deux refus s'affichent", async () => {
    serveur.refuse = true;
    await toucher("Tous les messages");
    await toucher("Ignorer les mentions @room");
    await attendre();
    expect(niveau()).toBeNull();
    expect(canal()?.ignoreRoomMention ?? false).toBe(false);
    expect(alertes()).toEqual([REFUS_NIVEAU, REFUS_ROOM]);
    expect(annonce()).toBe("");
    // Un réglage de plus : les refus déjà lus s'en vont.
    serveur.refuse = false;
    await toucher("Mentions et mots-clés");
    expect(alertes()).toEqual([]);
    await attendre();
    expect(niveau()).toBe("mentions");
    expect(alertes()).toEqual([]);
  });

  it("la rangée du téléphone dit « Activées », et le niveau déjà coché ne renvoie rien", async () => {
    expect(bouton("Notifications de ce téléphone").textContent).toBe("Notifications de ce téléphone Activées");
    await toucher("Par défaut");
    await attendre();
    expect(annonce()).toBe("");
    expect(alerte()).toBeNull();
  });
});
