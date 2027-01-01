// @vitest-environment jsdom
// Pièces jointes hors Tchap (#1724) : sans antivirus, la carte le dit, et rien n’est demandé au
// moteur avant le clic de la personne. Sur Tchap, l’antivirus décide, comme avant.

import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Backend, MediaVerdict, Message, SessionState } from "../lib/types";

const engine = vi.hoisted(() => ({ verdict: "unscanned" as string, calls: [] as string[] }));

vi.mock("../lib/links", async (original) => ({
  ...(await original<typeof import("../lib/links")>()),
  isTauri: () => true,
}));
vi.mock("../lib/tauri", () => ({
  createTauriBackend: (): Backend =>
    new Proxy(
      {
        mode: "tauri",
        mediaSrc: (id: string) => (engine.calls.push(`image ${id}`), `alpaga-media://localhost/${id}`),
        mediaScan: async () => engine.verdict as MediaVerdict,
        mediaAccept: async (id: string) => (engine.calls.push(`clic ${id}`), "accepted"),
        mediaSave: async (id: string) => (engine.calls.push(`enregistre ${id}`), "rapport.pdf"),
        mediaPlay: async (id: string) => (engine.calls.push(`lit ${id}`), new ArrayBuffer(4)),
      } as Record<string, unknown>,
      { get: (target, name: string) => (name in target ? target[name] : async () => undefined) },
    ) as unknown as Backend,
}));

// jsdom n’a pas `matchMedia`, que le thème lit dès son chargement.
window.matchMedia = ((media: string) => ({ media, matches: false, addEventListener() {} })) as unknown as typeof matchMedia;
const { MessageAttachment } = await import("./Attachments");
const { forgetVerdicts, UNSCANNED } = await import("../lib/attachments");
const { getState, setState, viewerImages } = await import("../lib/store");

const message = (id: string, kind: string, name: string) =>
  ({
    id,
    eventId: id,
    kind,
    body: name,
    attachment: { name, size: 2048, mimetype: null, width: 320, height: 200 },
  }) as unknown as Message;
const PHOTO = message("$photo", "image", "plan.png");
const REPORT = message("$rapport", "file", "rapport.pdf");
const VOICE = message("$vocal", "audio", "vocal.ogg");

let root: Root;
const text = () => document.body.textContent ?? "";
const named = (name: string) => document.querySelector<HTMLButtonElement>(`button[aria-label="${name}"]`);
const click = (name: string) => act(async () => named(name)!.click());

async function show(m: Message, otherServer: boolean) {
  const session = { kind: "ready", userId: "@a:exemple.test", displayName: "A", verified: true, otherServer };
  setState({ session: session as unknown as SessionState });
  document.body.innerHTML = "<div></div>";
  root = createRoot(document.body.firstElementChild!);
  await act(async () => root.render(<MessageAttachment m={m} attachment={m.attachment!} />));
}

beforeEach(() => {
  vi.useFakeTimers();
  engine.calls = [];
  setState({ foldImages: false, imageFolds: {} });
  forgetVerdicts();
});
// Un message déjà montré se réécrit 100 ms plus tard (`notify`) : arrêté ici, il ne part pas après la
// fin du fichier, la fenêtre de jsdom déjà démontée (« window is not defined », #1787).
afterEach(async () => {
  await act(async () => root.unmount());
  vi.clearAllTimers();
  vi.useRealTimers();
});

describe("hors Tchap", () => {
  beforeEach(() => {
    engine.verdict = "unscanned";
  });

  it("une image ne vient qu’après « Afficher », et le focus la suit", async () => {
    await show(PHOTO, true);
    expect(text()).toContain(UNSCANNED);
    expect(document.querySelector("img")).toBeNull();
    expect(named("Télécharger plan.png")).toBeNull();
    expect(engine.calls).toEqual([]);

    await click("Afficher plan.png");
    expect(engine.calls[0]).toBe("clic $photo");
    expect(document.querySelector("img")?.getAttribute("src")).toContain("$photo");
    expect(document.activeElement).toBe(named("Ouvrir plan.png"));
    expect(text()).toContain(UNSCANNED);
  });

  it("un fichier se télécharge sur un clic, et sa carte dit toujours qu’il n’est pas analysé", async () => {
    await show(REPORT, true);
    expect(text()).toContain(UNSCANNED);
    expect(engine.calls).toEqual([]);
    await click("Télécharger rapport.pdf");
    expect(engine.calls).toEqual(["clic $rapport", "enregistre $rapport"]);
    expect(text()).toContain("Enregistré");
    expect(text()).toContain(UNSCANNED);
  });

  it("un son ne se charge qu’après « Écouter »", async () => {
    URL.createObjectURL = () => "blob:essai";
    URL.revokeObjectURL = () => {};
    await show(VOICE, true);
    expect(engine.calls).toEqual([]);
    await click("Écouter vocal.ogg");
    expect(engine.calls).toEqual(["clic $vocal", "lit $vocal"]);
  });

  it("« Replier les images » laisse voir celle qu’on vient de demander (#1774)", async () => {
    setState({ foldImages: true });
    await show(PHOTO, true);
    await click("Afficher plan.png");
    expect(document.querySelector("img")?.getAttribute("src")).toContain("$photo");
  });

  it("en grand, ← et → ne passent qu’aux images déjà demandées", async () => {
    await show(PHOTO, true);
    await click("Afficher plan.png");
    const items = [PHOTO, message("$autre", "image", "autre.png")];
    const timelines = { c: { items } } as unknown as ReturnType<typeof getState>["timelines"];
    expect(viewerImages({ ...getState(), timelines }, "$photo").map((m) => m.eventId)).toEqual(["$photo"]);
  });
});

describe("sur Tchap", () => {
  it("l’antivirus décide : ni avertissement, ni clic à donner", async () => {
    engine.verdict = "clean";
    await show(REPORT, false);
    expect(text()).not.toContain(UNSCANNED);
    await click("Télécharger rapport.pdf");
    expect(engine.calls).toEqual(["enregistre $rapport"]);
  });

  it("une image repliée n’est pas demandée au moteur avant qu’on la rouvre (#1774)", async () => {
    engine.verdict = "clean";
    setState({ foldImages: true });
    await show(PHOTO, false);
    expect(document.querySelector("img")).toBeNull();
    expect(engine.calls).toEqual([]);
    expect(named("Image plan.png")?.getAttribute("aria-expanded")).toBe("false");

    await click("Image plan.png");
    expect(named("Image plan.png")?.getAttribute("aria-expanded")).toBe("true");
    expect(engine.calls).toContain("image $photo");
  });

  it("un fichier bloqué n’a aucun bouton", async () => {
    engine.verdict = "blocked";
    await show(PHOTO, false);
    expect(text()).toContain("Bloqué par l’antivirus de Tchap");
    expect(document.querySelector("button")).toBeNull();
    expect(engine.calls).toEqual([]);
  });
});
