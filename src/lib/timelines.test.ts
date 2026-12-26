// Mémoire de la page (#703) : les fils des canaux quittés depuis longtemps sont raccourcis.

import { describe, expect, it } from "vitest";
import type { TimelineState } from "./store";
import { RECENT_TIMELINES, TIMELINE_TAIL, trimTimelines, visitedFirst } from "./timelines";
import type { Message } from "./types";

function msg(room: string, i: number): Message {
  return {
    id: `${room}-${i}`,
    eventId: `$${room}-${i}`,
    sender: "@camille:exemple.fr",
    senderName: "Camille Martin",
    senderAvatar: null,
    ts: 1_766_000_000_000 + i * 60_000,
    body: `Message ${i} du canal ${room}, avec un peu de texte pour ressembler à une vraie phrase.`,
    html: null,
    kind: "text",
    attachment: null,
    own: false,
    highlighted: false,
    edited: false,
    reactions: [],
    thread: null,
    sendState: null,
    readers: [],
    readersCount: 0,
  };
}

function timeline(room: string, count: number): TimelineState {
  return {
    items: Array.from({ length: count }, (_, i) => msg(room, i)),
    atStart: true,
    loading: false,
    readMarker: null,
    focus: null,
  };
}

/** L’environnement de Node, sans ses types, absents de l’interface. */
const env = (globalThis as { process?: { env: Record<string, string | undefined> } }).process?.env ?? {};

/**
 * Une ligne de mesure, seule sur sa ligne : en annotation « Mesure » dans la CI. Vitest met ses
 * codes de couleur juste avant ce qu'un essai écrit, et GitHub ne reconnaît une annotation qu'en
 * début de ligne : la ligne vide les prend pour elle (#748).
 */
function report(line: string) {
  console.log(`${env.GITHUB_ACTIONS ? "\n::notice title=Mesure::" : ""}${line}`);
}

describe("fils raccourcis (#703)", () => {
  it("les fils ouverts et les derniers visités restent entiers, les autres gardent leurs derniers messages", () => {
    const timelines: Record<string, TimelineState> = {};
    for (let i = 0; i < RECENT_TIMELINES + 5; i++) timelines[`!c${i}`] = timeline(`c${i}`, TIMELINE_TAIL * 3);
    timelines["!court"] = timeline("court", 3);
    const recent = Array.from({ length: RECENT_TIMELINES }, (_, i) => `!c${i}`);

    const trimmed = trimTimelines(timelines, recent);
    expect(trimmed).not.toBeNull();
    for (const key of recent) expect(trimmed?.[key]).toBe(timelines[key]);
    const old = trimmed?.[`!c${RECENT_TIMELINES}`];
    expect(old?.items).toHaveLength(TIMELINE_TAIL);
    // Les plus récents, dans l'ordre.
    expect(old?.items[0].id).toBe(`c${RECENT_TIMELINES}-${TIMELINE_TAIL * 2}`);
    expect(old?.items[TIMELINE_TAIL - 1]?.id).toBe(`c${RECENT_TIMELINES}-${TIMELINE_TAIL * 3 - 1}`);
    expect(old?.atStart).toBe(false);
    // Un fil déjà court ne change pas.
    expect(trimmed?.["!court"]).toBe(timelines["!court"]);
  });

  it("rien à raccourcir : pas de changement d'état", () => {
    expect(trimTimelines({ "!a": timeline("a", TIMELINE_TAIL) }, [])).toBeNull();
  });

  it("visites : la dernière en tête, sans doublon, les plus anciennes oubliées", () => {
    let visited: string[] = [];
    for (let i = 0; i < RECENT_TIMELINES + 3; i++) visited = visitedFirst(visited, `!c${i}`);
    visited = visitedFirst(visited, "!c5");
    expect(visited[0]).toBe("!c5");
    expect(visited).toHaveLength(RECENT_TIMELINES);
    expect(new Set(visited).size).toBe(RECENT_TIMELINES);
    expect(visited).not.toContain("!c0");
  });

  it("mesure : une journée de 200 canaux visités, 300 messages remontés dans chacun", () => {
    const CANAUX = 200;
    const MESSAGES = 300;
    let before: Record<string, TimelineState> = {};
    let after: Record<string, TimelineState> = {};
    let visited: string[] = [];
    for (let i = 0; i < CANAUX; i++) {
      const key = `!canal-${i}`;
      // Avant #703 : tout reste jusqu'à la déconnexion.
      before = { ...before, [key]: timeline(`canal-${i}`, MESSAGES) };
      // Désormais : à chaque ouverture, les fils quittés depuis longtemps sont raccourcis.
      visited = visitedFirst(visited, key);
      after = { ...after, [key]: timeline(`canal-${i}`, MESSAGES) };
      after = trimTimelines(after, visited) ?? after;
    }
    const count = (t: Record<string, TimelineState>) => Object.values(t).reduce((n, x) => n + x.items.length, 0);
    const size = (t: Record<string, TimelineState>) => new TextEncoder().encode(JSON.stringify(t)).length;
    const mo = (bytes: number) => (bytes / 1024 / 1024).toFixed(1);
    report(
      `#703 : page, ${CANAUX} canaux visités de ${MESSAGES} messages : avant ${count(before)} messages gardés ` +
        `(${mo(size(before))} Mo en JSON) ; après ${count(after)} messages (${mo(size(after))} Mo en JSON)`,
    );
    expect(count(after)).toBe(RECENT_TIMELINES * MESSAGES + (CANAUX - RECENT_TIMELINES) * TIMELINE_TAIL);
    expect(count(before)).toBe(CANAUX * MESSAGES);
  });
});
