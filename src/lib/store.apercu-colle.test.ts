// @vitest-environment jsdom
// L'aperçu d'un lien se lit sans clic ni envoi (#16) : jamais celui d'une adresse collée derrière un
// autre texte (#1775), qui peut ne servir qu'une fois. Données fictives uniquement.

import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { richPaste } from "./richPaste";

const linkPreview = vi.hoisted(() => vi.fn(async (url: string) => ({ url, title: "Page", description: null, siteName: null, image: null })));
vi.mock("./demo", async (original) => {
  const demo = await original<typeof import("./demo")>();
  return { ...demo, createDemoBackend: () => Object.assign(demo.createDemoBackend(), { linkPreview }) };
});

beforeEach(() => {
  vi.useFakeTimers();
  sessionStorage.clear();
});
afterEach(() => void vi.useRealTimers());

it("la page d'une adresse collée derrière un autre texte n'est pas lue", async () => {
  const store = await import("./store");
  store.setAutoOpen(false);
  await store.enterDemo();
  await store.openChannel("general", true);
  const { markdown } = richPaste('<a href="https://service.exemple.fr/reinitialiser?jeton=abc123">cliquez ici</a>')!;
  expect(markdown).toBe("[cliquez ici](https://service.exemple.fr/reinitialiser?jeton=abc123)");
  store.setDraft("general", markdown);
  await vi.advanceTimersByTimeAsync(5_000);
  expect(linkPreview).not.toHaveBeenCalled();

  // Ni avec des blancs devant l'adresse, que le message accepte aussi.
  for (const target of [" https://service.exemple.fr/a?jeton=1", "\thttps://service.exemple.fr/a?jeton=1", " <https://service.exemple.fr/a?jeton=1>"]) {
    store.setDraft("general", `[cliquez ici](${target})`);
    await vi.advanceTimersByTimeAsync(5_000);
    expect(linkPreview).not.toHaveBeenCalled();
  }

  // Une adresse qui se lit dans le texte garde le sien.
  store.setDraft("general", `${markdown} ou https://exemple.fr/page`);
  await vi.advanceTimersByTimeAsync(5_000);
  expect(linkPreview).toHaveBeenCalledExactlyOnceWith("https://exemple.fr/page");
});
