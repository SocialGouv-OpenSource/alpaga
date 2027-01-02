// Fichiers joints côté page (#146), avec un faux moteur Tauri. Tant que le
// serveur n'a pas donné sa limite, un plafond de repli de 100 Mio s'applique,
// et la limite est relue au moment de l'envoi : un fichier trop gros n'est
// jamais lu en mémoire (`arrayBuffer`), même de plusieurs Go.

import { beforeEach, describe, expect, it, vi } from "vitest";
import { answerUncleaned, attachFiles, boot, cancelReply, closeModal, getState, notify, onSession, send, setState, type Replying } from "./store";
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
    /** Textes reçus par le moteur. */
    texts: [] as string[],
    /** Message cité par chacun de ces textes. */
    replies: [] as (string | null)[],
    /** Le serveur refuse les textes. */
    refusesTexts: false,
    /** « lent.pdf » n'est envoyé qu'à l'appel de cette fonction. */
    slowFileSent: () => {},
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
      // Une photo brute (DNG) : le moteur ne sait pas la nettoyer de sa position (#450).
      if (/\.dng$/.test(file.name) && !file.sendUncleaned) return "uncleaned";
      // Comme un serveur qui refuse le fichier (#452) ; « eicar.dng », une fois l'accord donné.
      if (/^eicar/.test(file.name)) throw new Error("fichier refusé par le serveur");
      if (file.name === "lent.pdf") await new Promise<void>((done) => (fake.slowFileSent = done));
      fake.sent.push(file.sendUncleaned ? `${file.name} (quand même)` : file.name);
      return "sent";
    },
    sendMessage: async (_room, _thread, body, _mentions, _previews, reply) => {
      fake.replies.push(reply ?? null);
      if (fake.refusesTexts) throw new Error("refusé");
      fake.texts.push(body);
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

  it.each([
    ["le même compte", false, ["Voici le clip"]],
    ["un autre compte pendant l'envoi du fichier", true, []],
  ])("le texte suit ses fichiers, %s (#1631)", async (_, changed, texts) => {
    fake.texts = [];
    const clip = attachment("clip.mp4", 2 * MIB);
    clip.arrayBuffer.mockImplementation(async () => {
      if (changed) {
        onSession({ kind: "loggedOut", error: null, kept: false });
        onSession({ kind: "ready", userId: "@suivant:example.org", displayName: "Suivant", avatar: null, verified: true });
      }
      return new ArrayBuffer(8);
    });
    await attachFiles(ROOM, [clip.file]);
    await send(ROOM, null, "Voici le clip");
    expect(fake.texts).toEqual(texts);
    expect(getState().drafts[ROOM] ?? "").toBe("");
  });
});

describe("fichiers refusés, annoncés aux lecteurs d'écran (RGAA 7.5, #452)", () => {
  beforeEach(async () => {
    Object.assign(fake, { limit: 20 * MIB, sent: [] });
    onSession({ kind: "loggedOut", error: null, kept: false });
    await boot();
  });

  it("trop volumineux à l'ajout : la carte le dit, l'annonce aussi", async () => {
    await attachFiles(ROOM, [attachment("rapport.pdf", 25 * MIB).file]);
    expect(composer()[0]).toMatchObject({ state: "error", error: "Trop volumineux : 25 Mio" });
    expect(getState().toast).toBe("rapport.pdf : trop volumineux, 20 Mio au plus");
  });

  it("plusieurs fichiers refusés à la fois : une seule annonce, qui les nomme tous", async () => {
    const files = [attachment("a.mp4", 21 * MIB), attachment("b.mp4", 30 * MIB), attachment("c.pdf", MIB)];
    await attachFiles(ROOM, files.map((f) => f.file));
    expect(getState().toast).toBe("a.mp4 et b.mp4 : trop volumineux, 20 Mio au plus par fichier");
  });

  it("refusé à l'envoi : la carte le dit, l'annonce aussi", async () => {
    await attachFiles(ROOM, [attachment("eicar.com", MIB).file]);
    await send(ROOM, null, "");
    expect(composer()[0]).toMatchObject({ state: "error", error: "Refusé à l’envoi" });
    expect(getState().toast).toBe("eicar.com n’a pas pu être envoyé");
    expect(fake.sent).toEqual([]);
  });
});

describe("photos et vidéos impossibles à nettoyer de leur position (#450)", () => {
  beforeEach(async () => {
    Object.assign(fake, { limit: 100 * MIB, sent: [] });
    onSession({ kind: "loggedOut", error: null, kept: false });
    await boot();
  });

  /**
   * Envoie la zone de saisie, et attend la question. L’envoi, qui ne s’achève qu’avec la
   * réponse, revient dans un objet : rendue seule, la promesse serait attendue ici.
   */
  async function sendAndWaitForQuestion() {
    const sending = send(ROOM, null, "");
    await vi.waitFor(() => expect(getState().modal).toBe("uncleaned-files"));
    return { sending };
  }

  it("une seule question pour toutes, après les autres fichiers ; sans accord, rien ne part", async () => {
    const files = ["releve.pdf", "photo-1.dng", "photo-2.dng"].map((name) => attachment(name, 10).file);
    await attachFiles(ROOM, files);
    const { sending } = await sendAndWaitForQuestion();
    expect(getState().uncleaned).toEqual({ names: ["photo-1.dng", "photo-2.dng"] });
    expect(fake.sent).toEqual(["releve.pdf"]);
    answerUncleaned(false);
    await sending;
    expect(fake.sent).toEqual(["releve.pdf"]);
    expect(getState().modal).toBeNull();
    expect(getState().uncleaned).toBeNull();
    expect(composer().map((f) => [f.file.name, f.state])).toEqual([
      ["photo-1.dng", "ready"],
      ["photo-2.dng", "ready"],
    ]);
  });

  it("« Envoyer quand même » les envoie, avec l’accord de l’agent", async () => {
    await attachFiles(ROOM, [attachment("photo.dng", 10).file]);
    const { sending } = await sendAndWaitForQuestion();
    answerUncleaned(true);
    await sending;
    expect(fake.sent).toEqual(["photo.dng (quand même)"]);
    expect(composer()).toEqual([]);
  });

  it("« Envoyer quand même », puis refusé par le serveur : annoncé aussi (#452)", async () => {
    await attachFiles(ROOM, [attachment("eicar.dng", 10).file]);
    const { sending } = await sendAndWaitForQuestion();
    answerUncleaned(true);
    await sending;
    expect(composer()[0]).toMatchObject({ state: "error", error: "Refusé à l’envoi" });
    expect(getState().toast).toBe("eicar.dng n’a pas pu être envoyé");
  });

  it("fermer la question (Échap, clic à côté), c’est ne pas envoyer", async () => {
    await attachFiles(ROOM, [attachment("photo.dng", 10).file]);
    const { sending } = await sendAndWaitForQuestion();
    closeModal();
    await sending;
    expect(fake.sent).toEqual([]);
    expect(getState().uncleaned).toBeNull();
    expect(composer().map((f) => f.state)).toEqual(["ready"]);
  });
});

describe("annonces de la région status", () => {
  it("le même texte deux fois de suite : la région est vidée, puis relue (remarque de QUALITE sur #452)", async () => {
    const text = "photo.dng n’a pas pu être envoyé";
    notify(text);
    expect(getState().toast).toBe(text);
    notify(text);
    expect(getState().toast).toBeNull();
    await vi.waitFor(() => expect(getState().toast).toBe(text));
  });

  it("« A », « A », puis « B » dans les 100 ms : la réécriture de « A » n’écrase pas « B »", async () => {
    notify("A");
    notify("A");
    notify("B");
    expect(getState().toast).toBe("B");
    await new Promise((done) => setTimeout(done, 200));
    expect(getState().toast).toBe("B");
  });
});

describe("réponse citée, avec un fichier joint (#2077)", () => {
  const quote = (eventId: string): Replying => ({ eventId, senderName: "Camille", excerpt: "…" });
  const quoted = () => getState().replying[ROOM]?.eventId;
  const reply = (eventId: string) => setState({ replying: { [ROOM]: quote(eventId) } });

  beforeEach(async () => {
    Object.assign(fake, { limit: 100 * MIB, sent: [], texts: [], replies: [], refusesTexts: false });
    onSession({ kind: "loggedOut", error: null, kept: false });
    await boot();
    await attachFiles(ROOM, [attachment("lent.pdf", 10).file]);
  });

  /** Envoie le fichier et `text` ; rend la main pendant l’envoi du fichier. */
  async function sendSlowly(text: string) {
    const sending = send(ROOM, null, text);
    await vi.waitFor(() => expect(composer()[0]?.state).toBe("sending"));
    return { sending };
  }

  it("choisie pendant l’envoi du fichier, elle reste pour le message suivant", async () => {
    const { sending } = await sendSlowly("Voici la note");
    reply("$autre");
    fake.slowFileSent();
    await sending;
    expect(fake.texts).toEqual(["Voici la note"]);
    expect(fake.replies).toEqual([null]);
    expect(quoted()).toBe("$autre");
  });

  it("affichée au moment d’« Envoyer », elle part avec le texte, même si une autre la suit", async () => {
    reply("$premier");
    const { sending } = await sendSlowly("Voici la note");
    expect(quoted()).toBeUndefined();
    reply("$autre");
    cancelReply(ROOM);
    fake.slowFileSent();
    await sending;
    expect(fake.replies).toEqual(["$premier"]);
  });

  it("le texte refusé, elle revient avec lui", async () => {
    // Le texte rendu cherche le curseur dans la page : ici, il n'y en a pas.
    vi.stubGlobal("document", { activeElement: null });
    fake.refusesTexts = true;
    reply("$premier");
    const { sending } = await sendSlowly("Voici la note");
    fake.slowFileSent();
    await sending;
    expect(getState().drafts[ROOM]).toBe("Voici la note");
    expect(quoted()).toBe("$premier");
  });

  it("un fichier sans texte la laisse en place", async () => {
    reply("$premier");
    const { sending } = await sendSlowly("");
    fake.slowFileSent();
    await sending;
    expect(quoted()).toBe("$premier");
  });
});
