// @vitest-environment jsdom
// La Synthèse de la démo `?synthese` (#1022) tient ce qu'un moteur tiendrait : chaque source date
// de la période de sa synthèse, y compris celle qu'« Actualiser » ajoute, et toutes mènent à un
// canal de la démo.

import { describe, expect, it, vi } from "vitest";

vi.hoisted(() => {
  window.history.replaceState(null, "", "/?synthese");
});

const { createDemoBackend } = await import("./demo");

describe("démo ?synthese (#1022)", () => {
  it("aucune synthèse ne cite un message direct : le moteur ne les lit jamais", async () => {
    const backend = createDemoBackend();
    const direct = new Set((await backend.roomsSnapshot()).channels.filter((c) => c.kind === "dm").map((c) => c.id));
    const cited = (await backend.digestState()).entries.flatMap((e) => e.items.flatMap((i) => i.sources.map((s) => s.roomId)));
    expect(direct.size).toBeGreaterThan(0);
    expect(cited.length).toBeGreaterThan(0);
    expect(cited.filter((id) => direct.has(id))).toEqual([]);
  });

  it("chaque source tombe dans la période de sa synthèse, dans un canal de la démo", async () => {
    vi.useFakeTimers({ toFake: ["setTimeout"] });
    const backend = createDemoBackend();
    await backend.on(new Proxy({}, { get: () => () => {} }) as never);
    const rooms = new Set((await backend.roomsSnapshot()).channels.map((c) => c.id));
    const before = await backend.digestState();
    const run = backend.digestRunNow();
    await vi.advanceTimersByTimeAsync(1_000);
    const after = await run;
    vi.useRealTimers();

    expect(before.entries).toHaveLength(3);
    expect(after.entries).toHaveLength(4);
    const outside: string[] = [];
    let sources = 0;
    for (const entry of after.entries) {
      expect(entry.from).toBeLessThanOrEqual(entry.to);
      expect(entry.to).toBeLessThanOrEqual(entry.ts);
      for (const item of entry.items) {
        for (const source of item.sources) {
          sources++;
          if (source.ts < entry.from || source.ts > entry.to || !rooms.has(source.roomId)) {
            outside.push(`${entry.id} : ${source.eventId} (${source.roomId})`);
          }
        }
      }
    }
    expect(outside).toEqual([]);
    expect(sources).toBeGreaterThan(8);
    // De la plus ancienne à la plus récente, et un point sans source pour cette branche de l'écran.
    expect(after.entries.map((e) => e.ts)).toEqual([...after.entries.map((e) => e.ts)].sort((a, b) => a - b));
    expect(after.entries.some((e) => e.items.some((i) => i.sources.length === 0))).toBe(true);
  });
});
