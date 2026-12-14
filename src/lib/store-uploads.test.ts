// Fichiers joints côté page (#146), avec un faux moteur Tauri. Tant que le
// serveur n'a pas donné sa limite, un plafond de repli de 100 Mio s'applique,
// et la limite est relue au moment de l'envoi : un fichier trop gros n'est
// jamais lu en mémoire (`arrayBuffer`), même de plusieurs Go.

import { beforeEach, describe, expect, it, vi } from "vitest";
import { attachFiles, boot, getState, onSession, send } from "./store";
import type { Backend, OutgoingFile } from "./types";

const engine = vi.hoisted(() => {
  const stored = new Map<string, string>();
  vi.stubGlobal("localStorage", {
    getItem: (key: string) => stored.get(key) ?? null,
    setItem: (key: string, value: string) => void stored.set(key, value),
    removeItem: (key: string) => void stored.delete(key),
  });
  vi.stubGlobal("window", globalThis);
  const fake = {
    /** Limite du serveur, en octets ; `null` : illisible. */
    limit: null as number | null,
    /** Fichiers reçus par le moteur, dans l'ordre. */
    sent: [] as string[],
  };
  const methods: Partial<Backend> = {
    mode: "tauri",
    on: async () => () => {},
    sessionState: async () => ({ kind: "ready", userId: "@vous:example.org", displayName: "Vous", avatar: null, verified: true }),
    roomsSnapshot: async () => ({ teams: [], channels: [], sections: [], sectionOrder: [] }),
    uploadLimit: async () => {
      if (fake.limit === null) throw new Error("limite du serveur illisible");
      return fake.limit;
    },
    sendFile: async (file: OutgoingFile) => {
      fake.sent.push(file.name);
    },
  };
  // Le reste du moteur ne sert pas ici : des promesses vides.
  const backend = new Proxy(methods, {
    get: (target, name: string) => target[name as keyof Backend] ?? (async () => undefined),
  }) as Backend;
  return { fake, backend };
});

vi.mock("./links", async (original) => ({ ...(await original<typeof import("./links")>()), isTauri: () => true }));
vi.mock("./tauri", () => ({ createTauriBackend: () => engine.backend }));

const { fake } = engine;
const MIB = 1024 * 1024;
const ROOM = "!salon:example.org";

/** Un fichier qui compte ses lectures, sans occuper sa taille en mémoire. */
function attachment(name: string, size: number) {
  const arrayBuffer = vi.fn(async () => new ArrayBuffer(8));
  return { file: { name, type: "video/mp4", size, arrayBuffer } as unknown as File, arrayBuffer };
}

const composer = () => getState().composerFiles[ROOM] ?? [];

describe("fichiers joints sans la limite du serveur", () => {
  beforeEach(async () => {
    Object.assign(fake, { limit: null, sent: [] });
    // Session neuve à chaque essai : fichiers joints et limite oubliés.
    onSession({ kind: "loggedOut", error: null, kept: false });
    await boot();
  });

  it("refuse sans le lire un fichier de plus de 100 Mio", async () => {
    const film = attachment("film.mp4", 3000 * MIB);
    await attachFiles(ROOM, [film.file]);
    expect(composer()[0]).toMatchObject({
      state: "error",
      error: "Trop volumineux : 3000 Mio",
      errorTitle: "100 Mio au plus par fichier",
    });
    await send(ROOM, null, "");
    expect(film.arrayBuffer).not.toHaveBeenCalled();
    expect(fake.sent).toEqual([]);
  });

  it("relit la limite avant l'envoi, et refuse avant de lire ce qui la dépasse", async () => {
    const video = attachment("reunion.mp4", 30 * MIB);
    await attachFiles(ROOM, [video.file]);
    expect(composer()[0].state).toBe("ready");
    // Le serveur répond enfin : 20 Mio au plus.
    fake.limit = 20 * MIB;
    await send(ROOM, null, "");
    expect(video.arrayBuffer).not.toHaveBeenCalled();
    expect(fake.sent).toEqual([]);
    expect(composer()[0]).toMatchObject({
      state: "error",
      error: "Trop volumineux : 30 Mio",
      errorTitle: "20 Mio au plus par fichier",
    });
  });

  it("envoie un fichier sous le plafond", async () => {
    const clip = attachment("clip.mp4", 2 * MIB);
    await attachFiles(ROOM, [clip.file]);
    await send(ROOM, null, "");
    expect(clip.arrayBuffer).toHaveBeenCalledTimes(1);
    expect(fake.sent).toEqual(["clip.mp4"]);
    expect(composer()).toEqual([]);
  });
});
