// @vitest-environment jsdom
//
// Le texte d'une action (`m.emote`) ou d'un avis (`m.notice`) sans HTML (#1021) : la citation
// de repli d'une réponse n'y est pas montrée, comme dans un message ordinaire ; une ligne citée
// tapée reste. Données fictives uniquement.

import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { enterDemo } from "../lib/store";
import type { Message } from "../lib/types";
import { MessageItem } from "./Messages";

// jsdom n'a pas `matchMedia`, que des modules lisent dès leur chargement.
vi.hoisted(() => {
  window.matchMedia = (query: string) =>
    ({ matches: false, media: query, addEventListener() {}, removeEventListener() {} }) as unknown as MediaQueryList;
});

let container: HTMLDivElement;
let root: Root;

beforeEach(async () => {
  (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
  vi.useFakeTimers();
  container = document.createElement("div");
  document.body.append(container);
  root = createRoot(container);
  await act(async () => {
    const demo = enterDemo();
    await vi.advanceTimersByTimeAsync(2_000);
    await demo;
  });
});

afterEach(() => {
  act(() => root.unmount());
  container.remove();
  vi.clearAllTimers();
  vi.useRealTimers();
});

async function shown(kind: "text" | "emote" | "notice", body: string, more: Partial<Message> = {}): Promise<string> {
  const m = {
    id: `${kind}1`,
    eventId: `$${kind}1`,
    own: false,
    kind,
    body,
    html: null,
    sender: "@paul:exemple.org",
    senderName: "Paul",
    ts: 1,
    reactions: [],
    readers: [],
    readersCount: 0,
    ...more,
  } as unknown as Message;
  await act(async () => root.render(<MessageItem m={m} grouped={false} roomId="general" threadRoot={null} avatarSize={36} />));
  return container.textContent ?? "";
}

for (const kind of ["emote", "notice"] as const) {
  it(`${kind} : sans la citation de repli d’une réponse, avec une ligne citée tapée (#1021)`, async () => {
    const quoted = await shown(kind, "> <@julie:exemple.gouv.fr> On se voit ?\n\nOui, à 14 h");
    expect(quoted).toContain("Oui, à 14 h");
    expect(quoted).not.toContain("julie");
    expect(await shown(kind, "> <3 merci\n\nÀ tous")).toContain("<3 merci");
  });
}

it("l’appareil non vérifié d’un auteur est dit sous le message, et lu avec lui (#1730)", async () => {
  const warning = "Chiffré par un appareil non vérifié par son propriétaire.";
  expect(await shown("text", "Bonjour", { deviceWarning: "unsignedDevice" })).toContain(warning);
  const message = container.querySelector(".msg")!;
  const read = message.getAttribute("aria-labelledby")!.split(" ");
  expect(document.getElementById(read[read.length - 1])?.textContent).toBe(warning);
  // En gris : beaucoup d’agents peuvent ne pas avoir vérifié leur appareil. Le rouge est pour
  // l’appareil d’un autre compte que l’auteur affiché.
  const red = () => container.querySelector(".msg-state.device")!.classList.contains("mismatched");
  expect(red()).toBe(false);
  await shown("text", "Bonjour", { deviceWarning: "unknownDevice" });
  expect(red()).toBe(false);
  await shown("text", "Bonjour", { deviceWarning: "mismatchedSender" });
  expect(red()).toBe(true);
  // Vérifié depuis : plus rien, ni à l’écran ni pour le lecteur d’écran.
  expect(await shown("text", "Bonjour")).not.toContain("appareil");
  expect(message.getAttribute("aria-labelledby")!.split(" ")).toHaveLength(read.length - 1);
});
