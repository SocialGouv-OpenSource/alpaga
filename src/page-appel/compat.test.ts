// L'app accepte macOS 13.0, donc Safari 16.1 ; matrix-js-sdk appelle deux fonctions de Safari 17.4.

import { afterEach, expect, it, vi } from "vitest";
import main from "./main.ts?raw";

type Recent = { withResolvers?: () => Deferred; any?: (signals: AbortSignal[]) => AbortSignal };
type Deferred = { promise: Promise<unknown>; resolve: (value: unknown) => void; reject: (why: unknown) => void };

const hosts = [
  [Promise as unknown as Recent, "withResolvers"],
  [AbortSignal as unknown as Recent, "any"],
] as const;
const native = hosts.map(([host, name]) => Object.getOwnPropertyDescriptor(host, name));

afterEach(() => hosts.forEach(([host, name], index) => Object.defineProperty(host, name, native[index]!)));

/** Un WebKit qui n'a pas ces fonctions, puis la page. */
async function old() {
  for (const [host, name] of hosts) delete (host as Record<string, unknown>)[name];
  vi.resetModules();
  await import("./compat");
  return { resolvers: (Promise as unknown as Recent).withResolvers!, any: (AbortSignal as unknown as Recent).any! };
}

it("sans Promise.withResolvers, la page en fournit une qui tient et qui rompt", async () => {
  const { resolvers } = await old();
  const kept = resolvers.call(Promise);
  kept.resolve("tenue");
  await expect(kept.promise).resolves.toBe("tenue");
  const broken = resolvers.call(Promise);
  broken.reject(new Error("rompue"));
  await expect(broken.promise).rejects.toThrow("rompue");
});

it("sans AbortSignal.any, le premier abandon l'emporte, avec sa raison", async () => {
  const { any } = await old();
  const [first, second] = [new AbortController(), new AbortController()];
  const either = any([first.signal, second.signal]);
  expect(either.aborted).toBe(false);
  second.abort("la seconde");
  first.abort("la première");
  expect([either.aborted, either.reason]).toEqual([true, "la seconde"]);
  expect(any([new AbortController().signal, first.signal]).reason).toBe("la première");
});

it("la page charge ces fonctions avant toute bibliothèque", () => {
  const imports = [...main.matchAll(/^import .*?"([^"]+)";$/gm)].map(([, from]) => from);
  expect(imports.slice(0, 2)).toEqual(["./silence", "./compat"]);
});
