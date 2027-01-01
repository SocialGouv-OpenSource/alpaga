// @vitest-environment node
// Ce que les deux constructions prennent : les bibliothèques de la page d'appel n'entrent pas dans
// la page du chat, et le chiffrement de Matrix en WebAssembly n'entre pas dans la page d'appel.

import { build, type Rolldown } from "vite";
import { expect, it } from "vitest";

const LIBRARIES = /\/node_modules\/(matrix-js-sdk|matrix-widget-api|livekit-client)\//;

async function built(configFile: string) {
  const result = await build({ configFile, logLevel: "silent", build: { write: false } });
  const output = (Array.isArray(result) ? result : [result as Rolldown.RolldownOutput]).flatMap((one) => one.output);
  const modules = output.flatMap((file) => (file.type === "chunk" ? file.moduleIds : [])).map((id) => id.replace(/\\/g, "/"));
  return { files: output.map((file) => file.fileName), modules };
}

it("la page du chat ne prend aucune des bibliothèques d'appel", { timeout: 120_000 }, async () => {
  const { modules } = await built("vite.config.ts");
  expect(modules.length, "aucun module lu").toBeGreaterThan(50);
  expect(modules.filter((id) => LIBRARIES.test(id))).toEqual([]);
});

it("la page d'appel ne prend pas le chiffrement de Matrix en WebAssembly, et joint ses licences", { timeout: 120_000 }, async () => {
  const { files, modules } = await built("vite.config.appel.ts");
  expect(modules.filter((id) => LIBRARIES.test(id)).length, "bibliothèques absentes").toBeGreaterThan(0);
  expect(modules.filter((id) => id.includes("matrix-sdk-crypto-wasm"))).toEqual([]);
  expect(files.filter((file) => file.endsWith(".wasm"))).toEqual([]);
  expect(files).toContain("LICENCES.txt");
  // Sans ce fichier, rien ne serait chiffré : `build.rs` s'arrête sur le même nom.
  expect(files.filter((file) => /^assets\/livekit-client\.e2ee\.worker-.*\.js$/.test(file))).toHaveLength(1);
});
