// Rangées d'une liste de messages : séparateurs de jour, changements de membres
// regroupés, et messages groupés par auteur. Sans React, pour les tests.

import { sameDay } from "./format";
import type { Message } from "./types";

const GROUP_WINDOW = 5 * 60 * 1000;

export type Row =
  | { type: "day"; key: string; ts: number }
  | { type: "system"; key: string; items: Message[] }
  | { type: "msg"; key: string; m: Message; grouped: boolean };

/** `after` : horodatage du message qui précède la liste (racine d'un fil), pour éviter un séparateur inutile. */
export function buildRows(items: Message[], after?: number): Row[] {
  const rows: Row[] = [];
  let prev: Message | null = null;
  for (const m of items) {
    const reference = prev?.ts ?? after;
    if (reference === undefined || !sameDay(reference, m.ts)) rows.push({ type: "day", key: `day-${m.id}`, ts: m.ts });
    if (m.kind === "membership") {
      const last = rows[rows.length - 1];
      if (last?.type === "system") last.items.push(m);
      else rows.push({ type: "system", key: m.id, items: [m] });
    } else {
      const grouped =
        !!prev &&
        prev.kind !== "membership" &&
        prev.sender === m.sender &&
        sameDay(prev.ts, m.ts) &&
        m.ts - prev.ts < GROUP_WINDOW &&
        !prev.thread;
      rows.push({ type: "msg", key: m.id, m, grouped });
    }
    prev = m;
  }
  return rows;
}

type DayRow = Extract<Row, { type: "day" }>;
type ItemRow = Exclude<Row, { type: "day" }>;

/**
 * Les rangées, jour par jour. La clé d'un jour est sa date, pas son premier message :
 * l'historique chargé plus haut ne recrée pas les messages déjà affichés.
 */
export function byDay(rows: Row[]) {
  const days: { key: string; day: DayRow | null; rows: ItemRow[] }[] = [];
  const seen = new Map<string, number>();
  for (const row of rows) {
    if (row.type === "day") {
      const date = new Date(row.ts).toDateString();
      const n = (seen.get(date) ?? 0) + 1;
      seen.set(date, n);
      days.push({ key: n > 1 ? `${date}#${n}` : date, day: row, rows: [] });
    } else {
      if (!days.length) days.push({ key: "suite", day: null, rows: [] });
      days[days.length - 1].rows.push(row);
    }
  }
  return days;
}
