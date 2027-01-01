// @vitest-environment jsdom
// La carte du message visé par un lien (#1814), avec la démo : ce qu'elle montre, ce qu'elle tait, et
// ce qui ne se demande pas. Données fictives uniquement.

import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { LinkedMessage } from "../lib/types";

const linkedMessage = vi.hoisted(() => vi.fn<(roomId: string, eventId: string) => Promise<LinkedMessage | null>>());
vi.mock("../lib/demo", async (original) => {
  const demo = await original<typeof import("../lib/demo")>();
  return { ...demo, createDemoBackend: () => Object.assign(demo.createDemoBackend(), { linkedMessage }) };
});
(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const LINK = "https://matrix.to/#/%23general:demo/$vise";
const FOUND: LinkedMessage = {
  sender: "@nh:demo", senderName: "Nadia Haddad", senderAvatar: null, excerpt: "Séminaire le 18", ts: new Date(2026, 11, 18, 8, 30).getTime(), threadRoot: null,
};
let root: Root;
let box: HTMLElement;
let store: typeof import("../lib/store");

async function show(body: string) {
  const { RichBody } = await import("../lib/markdown");
  const { LinkedMessages } = await import("./LinkedMessages");
  await act(async () => root.render(<RichBody body={body} after={(_, targets) => <LinkedMessages targets={targets} />} />));
}
const cards = () => [...box.querySelectorAll("button.linked-message")].map((card) => card.textContent);
const waiting = () => box.querySelectorAll("div.linked-message").length;

beforeEach(async () => {
  vi.resetModules();
  vi.stubGlobal("matchMedia", () => ({ matches: false, addEventListener: () => {}, removeEventListener: () => {} }));
  linkedMessage.mockReset().mockResolvedValue(FOUND);
  store = await import("../lib/store");
  store.setAutoOpen(false);
  await store.enterDemo();
  await vi.waitFor(() => expect(store.getState().channels.length).toBeGreaterThan(0));
  box = document.body.appendChild(document.createElement("div"));
  root = createRoot(box);
});
afterEach(async () => {
  await act(async () => root.unmount());
  box.remove();
  vi.unstubAllGlobals();
});

it("l'auteur, le canal, la date et le début du texte ; sa place est gardée en attendant", async () => {
  let answer = (_: LinkedMessage | null) => {};
  linkedMessage.mockImplementation(() => new Promise((resolve) => (answer = resolve)));
  await show(`Vu ici : ${LINK} et encore [là](${LINK})`);
  expect([waiting(), cards()]).toEqual([1, []]);
  await act(async () => answer(FOUND));
  expect(waiting()).toBe(0);
  expect(cards()).toEqual([expect.stringMatching(/Aller au message de Nadia Haddad #général · .*18 décembre.* à 08:30\u00a0: Séminaire le 18$/)]);
  expect(linkedMessage).toHaveBeenCalledExactlyOnceWith("general", "$vise");
});

it("d'un canal dont on n'est pas membre : ni carte, ni place, ni demande", async () => {
  await show("https://matrix.to/#/%23ailleurs:demo/$vise https://matrix.to/#/!ailleurs:demo/$vise https://matrix.to/#/%23general:demo");
  expect([waiting(), cards()]).toEqual([0, []]);
  expect(linkedMessage).not.toHaveBeenCalled();
});

it("rien à montrer, ou pas de réponse : le lien reste seul, et l'échec se redemande", async () => {
  linkedMessage.mockResolvedValueOnce(null);
  await show(LINK);
  expect([waiting(), cards()]).toEqual([0, []]);
  linkedMessage.mockRejectedValueOnce(new Error("le serveur ne répond pas."));
  const other = LINK.replace("$vise", "$autre");
  await show(other);
  expect([waiting(), cards()]).toEqual([0, []]);
  await show("rien");
  await show(other);
  expect(cards()).toHaveLength(1);
});

it("supprimé sous les yeux, ou son auteur ignoré : la carte s'en va", async () => {
  await act(() => store.openChannel("general", true));
  const first = () => store.getState().timelines.general?.items[0];
  await vi.waitFor(() => expect(first()?.eventId).toBeTruthy());
  const message = first()!;
  await show(LINK.replace("$vise", message.eventId!));
  expect(cards()).toHaveLength(1);
  await act(async () => store.setState({ ignoredUsers: ["@nh:demo"] }));
  expect(cards()).toEqual([]);
  await act(async () => store.setState({ ignoredUsers: [] }));
  expect(cards()).toHaveLength(1);
  // Supprimé par la démo, pas posé dans l'état : elle republie la conversation quand elle veut.
  store.askDelete("general", null, message);
  await act(async () => void (await store.confirmDelete()));
  await act(() => vi.waitFor(() => expect(first()?.kind).toBe("redacted")));
  expect(cards()).toEqual([]);
});

it("pas plus de trois cartes, et celles d'un texte masqué restent cachées", async () => {
  await show([1, 2, 3, 4].map((n) => `https://matrix.to/#/%23general:demo/$m${n}`).join(" "));
  expect(cards()).toHaveLength(3);
  const { messageTargets } = await import("../lib/markdown");
  expect(messageTargets("x", `<span data-mx-spoiler><a href="${LINK}">là</a></span>`)).toEqual([]);
});
