// Messages enregistrés retrouvés sur tous les appareils (#26), côté page, avec un
// faux moteur Tauri : les ajouts et retraits partent un par un et la réponse du
// dernier fait foi ; une liste venue d'un autre appareil remplace la copie
// affichée, sauf pendant un envoi ; un échec rend la liste du moteur.

import { beforeEach, describe, expect, it, vi } from "vitest";
import { boot, getState, onSession, removeSaved, toggleSaved } from "./store";
import type { Backend, BackendEvents, Message, SavedMessage } from "./types";

const engine = vi.hoisted(() => {
  const stored = new Map<string, string>();
  vi.stubGlobal("localStorage", {
    getItem: (key: string) => stored.get(key) ?? null,
    setItem: (key: string, value: string) => void stored.set(key, value),
    removeItem: (key: string) => void stored.delete(key),
  });
  vi.stubGlobal("window", globalThis);
  const fake = {
    handlers: null as BackendEvents | null,
    /** La liste du compte, côté moteur. */
    list: [] as SavedMessage[],
    /** Ajouts et retraits reçus, dans l'ordre. */
    calls: [] as string[],
    /** Réponses retenues jusqu'à `release` ; sinon, aussitôt. */
    hold: false,
    held: [] as Array<() => void>,
    fail: false,
  };
  const answer = (call: string, apply: () => void) =>
    new Promise<SavedMessage[]>((resolve, reject) => {
      fake.calls.push(call);
      const run = () => {
        if (fake.fail) return reject(new Error("Tchap a refusé la liste des messages enregistrés"));
        apply();
        resolve(fake.list);
      };
      if (fake.hold) fake.held.push(run);
      else run();
    });
  const methods: Partial<Backend> = {
    mode: "tauri",
    on: async (handlers) => {
      fake.handlers = handlers;
      return () => {};
    },
    sessionState: async () => ({ kind: "ready", userId: "@vous:example.org", displayName: "Vous", avatar: null, verified: true }),
    roomsSnapshot: async () => ({ teams: [], channels: [], sections: [], sectionOrder: [] }),
    savedList: async () => fake.list,
    savedImport: async () => fake.list,
    savedAdd: (entry) =>
      answer(`+${entry.key}`, () => {
        fake.list = [entry, ...fake.list.filter((x) => x.key !== entry.key)];
      }),
    savedRemove: (key) =>
      answer(`-${key}`, () => {
        fake.list = fake.list.filter((x) => x.key !== key);
      }),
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

function saved(key: string, body = `Message ${key}`): SavedMessage {
  return { key, roomId: "!salon:example.org", threadRoot: null, sender: "@alice:example.org", senderName: "Alice", senderAvatar: null, body, ts: 1 };
}

function message(eventId: string | null): Message {
  return { id: eventId ?? "local-1", eventId, sender: "@alice:example.org", senderName: "Alice", senderAvatar: null, body: `Message ${eventId}`, ts: 1 } as Message;
}

const keys = () => getState().saved.map((x) => x.key);

/** Libère la prochaine réponse retenue. */
async function releaseOne() {
  await vi.waitFor(() => expect(fake.held.length).toBeGreaterThan(0));
  fake.held.shift()!();
  await new Promise((resolve) => setTimeout(resolve, 0));
}

describe("messages enregistrés sur tous les appareils", () => {
  beforeEach(async () => {
    // Réponses retenues par un essai précédent : elles arrivent, hors session.
    fake.held.splice(0).forEach((run) => run());
    Object.assign(fake, { list: [saved("$z")], calls: [], hold: false, held: [], fail: false });
    // Session neuve à chaque essai : la liste est relue.
    onSession({ kind: "loggedOut", error: null, kept: false });
    await boot();
    await vi.waitFor(() => expect(keys()).toEqual(["$z"]));
  });

  it("l'ajout et le retrait partent un par un ; la réponse du dernier fait foi", async () => {
    fake.hold = true;
    toggleSaved("!salon:example.org", null, message("$a"));
    toggleSaved("!salon:example.org", null, message("$b"));
    removeSaved("$z");
    expect(keys()).toEqual(["$b", "$a"]);
    await vi.waitFor(() => expect(fake.held).toHaveLength(1));
    // Le téléphone en enregistre un autre pendant les envois : la liste attend.
    fake.list = [saved("$tel"), ...fake.list];
    fake.handlers!.savedMessages(fake.list);
    expect(keys()).toEqual(["$b", "$a"]);
    // Les premières réponses ne changent rien à l'écran : d'autres envois suivent.
    await releaseOne();
    expect(keys()).toEqual(["$b", "$a"]);
    await releaseOne();
    expect(keys()).toEqual(["$b", "$a"]);
    await releaseOne();
    await vi.waitFor(() => expect(keys()).toEqual(["$b", "$a", "$tel"]));
    expect(fake.calls).toEqual(["+$a", "+$b", "-$z"]);
  });

  it("une liste venue d'un autre appareil remplace la copie affichée", () => {
    fake.handlers!.savedMessages([saved("$tel"), saved("$z")]);
    expect(keys()).toEqual(["$tel", "$z"]);
  });

  it("un message pas encore envoyé ne s'enregistre pas", () => {
    toggleSaved("!salon:example.org", null, message(null));
    expect(keys()).toEqual(["$z"]);
    expect(fake.calls).toEqual([]);
    expect(getState().toast).toMatch(/^Message pas encore envoyé/);
  });

  it("après un échec, la liste du moteur revient", async () => {
    fake.fail = true;
    toggleSaved("!salon:example.org", null, message("$a"));
    expect(keys()).toEqual(["$a", "$z"]);
    await vi.waitFor(() => expect(keys()).toEqual(["$z"]));
    expect(getState().toast).toMatch(/^Tchap a refusé/);
  });
});
