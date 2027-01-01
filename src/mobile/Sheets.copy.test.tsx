// @vitest-environment jsdom
//
// Les copies de la feuille d'actions d'un message, au téléphone : « Copier le texte » (#1021)
// n'a pas la citation de repli d'une réponse, comme au bureau, et une ligne citée tapée reste ;
// « Copier le lien » (#958) est celui du message, pas celui du canal. Données fictives uniquement.

import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { enterDemo, getState, setState } from "../lib/store";
import type { Message } from "../lib/types";
import { closeSheet, openSheet } from "./nav";
import { ActionSheet } from "./Sheets";

const copied = vi.hoisted(() => ({ texts: [] as string[] }));

vi.mock("../lib/clipboard", async (original) => ({
  ...(await original<typeof import("../lib/clipboard")>()),
  copyText: async (text: string) => void copied.texts.push(text),
}));

let container: HTMLDivElement;
let root: Root;

beforeEach(async () => {
  (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
  vi.useFakeTimers();
  copied.texts = [];
  container = document.createElement("div");
  document.body.append(container);
  root = createRoot(container);
  await act(async () => {
    const demo = enterDemo();
    await vi.advanceTimersByTimeAsync(2_000);
    await demo;
  });
  await act(async () => root.render(<ActionSheet />));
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

async function copieAvec(bouton: string, body: string): Promise<string | undefined> {
  const m = {
    id: "copie1",
    eventId: "$copie1",
    own: false,
    kind: "text",
    body,
    html: null,
    sender: "@paul:exemple.org",
    senderName: "Paul",
    ts: 1,
    reactions: [],
    readers: [],
    readersCount: 0,
  } as unknown as Message;
  setState((s) => ({
    timelines: { ...s.timelines, general: { ...s.timelines.general, items: [m] } } as typeof s.timelines,
  }));
  await act(async () => openSheet({ kind: "message", roomId: "general", threadRoot: null, messageId: "copie1" }));
  const copy = [...container.querySelectorAll("button")].find((b) => (b.textContent ?? "").startsWith(bouton));
  if (!copy) throw new Error(`pas de bouton « ${bouton} »`);
  await act(async () => copy.click());
  await act(() => vi.advanceTimersByTimeAsync(100));
  return copied.texts[copied.texts.length - 1];
}

const copiedFrom = (body: string) => copieAvec("Copier le texte", body);

it("copie le texte d’une réponse sans sa citation de repli (#1021)", async () => {
  expect(await copiedFrom("> <@julie:exemple.gouv.fr> On se voit ?\n\nOui, à 14 h")).toBe("Oui, à 14 h");
});

it("copie une ligne citée tapée en tête (#1021)", async () => {
  expect(await copiedFrom("> <3 merci\n\nÀ tous")).toBe("> <3 merci\n\nÀ tous");
});

it("« Copier le lien » copie le lien du message, pas celui du canal (#958)", async () => {
  const lien = await copieAvec("Copier le lien", "On se voit à 14 h.");
  // Le lien du salon, puis l'identifiant du message : c'est lui que Tchap ouvrira.
  const forme = /^https:\/\/matrix\.to\/#\/([^/?]+)\/(\$copie1)\?via=/.exec(lien ?? "");
  expect(forme, `lien copié : ${lien}`).not.toBeNull();
  // L'annonce de la copie, comme au bureau ; le jsdom n'est pas Android, le système ne confirme pas à sa place.
  expect(getState().toast).toBe("Lien du message copié : collé dans un document, il ouvre le message dans Tchap.");
});
