// @vitest-environment jsdom
// Partage reçu sur iPhone (#962) : aucun pont, la page le demande au moteur (`incoming.rs`), qui
// lit ce que l’extension de partage a rangé.

import { afterEach, beforeEach, expect, it, vi } from "vitest";

const invoke = vi.fn<(command: string, args?: Record<string, unknown>) => Promise<unknown>>();
vi.mock("@tauri-apps/api/core", async (original) => ({
  ...(await original<typeof import("@tauri-apps/api/core")>()),
  invoke: (command: string, args?: Record<string, unknown>) => invoke(command, args),
}));
vi.mock("../lib/links", async (original) => ({
  ...(await original<typeof import("../lib/links")>()),
  isTauri: () => true,
}));
vi.mock("./platform", async (original) => ({ ...(await original<typeof import("./platform")>()), IS_IPHONE: true }));
const attachFiles = vi.fn<(key: string, files: File[]) => Promise<void>>(async () => {});
vi.mock("../lib/store", async (original) => ({
  ...(await original<typeof import("../lib/store")>()),
  attachFiles: (key: string, files: File[]) => attachFiles(key, files),
  openChannel: async () => {},
}));

const { getState, setState } = await import("../lib/store");
const { checkIncoming, placeIncoming, readManifest } = await import("./incoming");

/** Réponses de `share_pending`, dans l’ordre ; vide ensuite. */
let answers: object[] = [];
const BYTES = new Uint8Array([98, 111, 110, 106, 111, 117, 114]);

beforeEach(() => {
  vi.useFakeTimers();
  invoke.mockReset().mockImplementation(async (command, args) => {
    if (command === "share_pending") return answers.length ? JSON.stringify(answers.shift()) : "";
    // Trois octets à la fois : la page les remet bout à bout.
    if (command === "share_read") return BYTES.slice(Number(args?.offset), Number(args?.offset) + 3).buffer;
    return undefined;
  });
  setState({ toast: null });
});
afterEach(() => vi.useRealTimers());

const calls = (command: string) => invoke.mock.calls.filter(([name]) => name === command);

it("copie en cours : la page redemande, sans attendre un signal que l’extension ne donne pas", async () => {
  answers = [{ receiving: true }, { interrupted: true }];
  await checkIncoming();
  expect(calls("share_pending")).toHaveLength(1);
  await vi.advanceTimersByTimeAsync(1000);
  expect(calls("share_pending").length).toBeGreaterThan(1);
  expect(getState().toast).toBe("Un partage a été interrompu avant la fin. Partagez-le à nouveau.");
});

it("le fichier est relu en entier, joint, puis sa copie effacée ; il n’est plus proposé", async () => {
  const json = { id: "a", at: Date.now(), files: [{ name: "note.txt", type: "text/plain", size: BYTES.length }] };
  answers = [json, json];
  await checkIncoming();
  const share = readManifest(json)!;
  expect(await placeIncoming(share, "!salon:example.org")).toBeNull();
  const [file] = attachFiles.mock.calls[0][1];
  expect([file.name, await file.text()]).toEqual(["note.txt", "bonjour"]);
  expect(calls("share_drop")).toEqual([["share_drop", { id: "a" }]]);
  // Une seconde réponse, partie avant l’effacement, ne le ramène pas.
  await checkIncoming();
  expect(await placeIncoming(share, "!salon:example.org")).toBeNull();
  expect(attachFiles).toHaveBeenCalledTimes(1);
});
