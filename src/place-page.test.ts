// @vitest-environment node
// `outils/place-page.mjs` (#1698) traduit la place d'une erreur de la page livrée. Il ne dit vrai que
// si la page construite avec ses cartes est, octet pour octet, celle que l'agent a reçue.

// @ts-expect-error pas de types de Node dans ce dépôt
import process from "node:process";
import { expect, it } from "vitest";
// @ts-expect-error un script de outils/, sans types
import { buildPage, origin } from "../outils/place-page.mjs";

type Files = Map<string, string | Uint8Array>;
const text = (file: string | Uint8Array | undefined) => (typeof file === "string" ? file : new TextDecoder().decode(file));

it("la page avec ses cartes est celle qui est livrée, et une place y ramène à notre code", { timeout: 120_000 }, async () => {
  const shipped: Files = await buildPage(process.cwd(), false);
  const mapped: Files = await buildPage(process.cwd(), true);
  const scripts = [...shipped.keys()].filter((name) => name.endsWith(".js"));
  expect(scripts.length).toBeGreaterThan(3);
  expect([...shipped.keys()].filter((name) => text(shipped.get(name)) !== text(mapped.get(name)))).toEqual([]);

  // Un texte de l'interface, cherché dans la page réduite. S'il change, en prendre un autre.
  const needle = "Aller à ou rechercher…";
  const name = scripts.find((one) => text(shipped.get(one)).includes(needle));
  expect(name, "texte introuvable dans la page").toBeDefined();
  const before = text(shipped.get(name!)).split(needle)[0].split("\n");
  const place = origin(mapped, name, before.length, before[before.length - 1].length + 1);
  expect(place).toMatch(/^src\/components\/Navigation\.tsx:\d+:\d+$/);
  expect(origin(mapped, "absent.js", 1, 1)).toBeUndefined();
});
