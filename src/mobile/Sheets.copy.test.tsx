// @vitest-environment jsdom
//
// « Copier le texte » au téléphone (#1021) : le texte copié n'a pas la citation de repli d'une
// réponse, comme au bureau ; une ligne citée tapée reste. Données fictives uniquement.

import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { enterDemo, setState } from "../lib/store";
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

async function copiedFrom(body: string): Promise<string | undefined> {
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
  const copy = [...container.querySelectorAll("button")].find((b) => (b.textContent ?? "").startsWith("Copier le texte"));
  if (!copy) throw new Error("pas de bouton « Copier le texte »");
  await act(async () => copy.click());
  await act(() => vi.advanceTimersByTimeAsync(100));
  return copied.texts[copied.texts.length - 1];
}

it("copie le texte d’une réponse sans sa citation de repli (#1021)", async () => {
  expect(await copiedFrom("> <@julie:agent.tchap.gouv.fr> On se voit ?\n\nOui, à 14 h")).toBe("Oui, à 14 h");
});

it("copie une ligne citée tapée en tête (#1021)", async () => {
  expect(await copiedFrom("> <3 merci\n\nÀ tous")).toBe("> <3 merci\n\nÀ tous");
});
