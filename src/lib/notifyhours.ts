// « Me prévenir seulement à ces heures » (#1813) : quand l’appareil se tait, et jusqu’à quand.
// Le moteur décide de chaque bannière, à l’heure où elle arrive ; la page calcule ce qu’elle
// affiche, au calendrier local, qui suit les changements d’heure.

import type { DoNotDisturb, NotifyHours } from "./types";

/** Proposé quand on active le réglage : du lundi au vendredi, de 9 h à 18 h. */
export const DEFAULT_HOURS: NotifyHours = { enabled: false, days: [1, 2, 3, 4, 5], from: "09:00", to: "18:00" };

/** Les jours de la semaine, du lundi (1) au dimanche (7). */
export const WEEK = ["lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche"];

/** L’heure « HH:MM » du jour local situé `shift` jours après celui de `now`. */
function at(now: number, shift: number, clock: string): number {
  const d = new Date(now);
  const [hours, minutes] = clock.split(":").map(Number);
  // En une fois : un jour changé à part garderait l’heure de `now`, qui peut ne pas exister ce jour-là.
  return new Date(d.getFullYear(), d.getMonth(), d.getDate() + shift, hours, minutes).getTime();
}

/** La plage se termine le lendemain : « 22:00 à 06:00 », ou une même heure, soit un jour entier. */
export const overnight = (hours: NotifyHours) => hours.to <= hours.from;

/** La plage du jour situé `shift` jours après celui de `now`, si ce jour est choisi. */
function range(hours: NotifyHours, now: number, shift: number): [number, number] | null {
  const from = at(now, shift, hours.from);
  const day = new Date(at(now, shift, "12:00")).getDay() || 7;
  return hours.days.includes(day) ? [from, at(now, shift + (overnight(hours) ? 1 : 0), hours.to)] : null;
}

/** Hors des heures choisies à `now` : l’heure de reprise. Null dans ces heures, ou sans réglage. */
export function silentUntil(hours: NotifyHours | null | undefined, now: number): number | null {
  // Aucun jour : le réglage ne dit rien, plutôt que de couper les notifications pour toujours.
  if (!hours?.enabled || !hours.days.length) return null;
  let next: number | null = null;
  // Depuis la veille, dont la plage peut passer minuit, jusqu’au même jour de la semaine suivante.
  for (let shift = -1; shift <= 7; shift++) {
    const found = range(hours, now, shift);
    if (!found) continue;
    if (found[0] <= now && now < found[1]) return null;
    if (found[0] > now && (next === null || found[0] < next)) next = found[0];
  }
  return next;
}

export interface Quiet {
  /** Reprise des bannières et des sons ; null : quand l’agent arrêtera « Ne pas déranger ». */
  until: number | null;
  /** Par les heures choisies, sans « Ne pas déranger » : il n’y a rien à arrêter. */
  scheduled: boolean;
}

/**
 * L’appareil se tait-il à `now`, et jusqu’à quand, « Ne pas déranger » et les heures choisies mis
 * ensemble : une heure de « Ne pas déranger » prise à 17 h 30 mène au lendemain si la plage finit à 18 h.
 */
export function quietAt(manual: DoNotDisturb | null, hours: NotifyHours | null | undefined, now: number): Quiet | null {
  const asked = manual !== null && (manual.until === null || now < manual.until);
  if (asked && manual.until === null) return { until: null, scheduled: false };
  const start = asked ? (manual.until ?? now) : now;
  const until = silentUntil(hours, start) ?? start;
  if (until === now) return null;
  return { until, scheduled: !asked };
}
