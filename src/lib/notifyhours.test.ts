// « Me prévenir seulement à ces heures » (#1813) : le silence et sa fin, au calendrier local.
// Les dates sont prises dans l'heure de la machine, quelle qu'elle soit.

import { describe, expect, it } from "vitest";
import { quietAt, silentUntil } from "./notifyhours";
import type { NotifyHours } from "./types";

/** Janvier 2027 : le 1er est un vendredi, le 4 un lundi. */
const jan = (day: number, hours: number, minutes = 0) => new Date(2027, 0, day, hours, minutes).getTime();
const office: NotifyHours = { enabled: true, days: [1, 2, 3, 4, 5], from: "09:00", to: "18:00" };

describe("silentUntil", () => {
  it("rien dans les heures choisies, bornes comprises au début seulement", () => {
    expect(silentUntil(office, jan(4, 9))).toBeNull();
    expect(silentUntil(office, jan(4, 17, 59))).toBeNull();
    expect(silentUntil(office, jan(4, 18))).toBe(jan(5, 9));
  });

  it("le matin même, le lendemain, ou après le week-end", () => {
    expect(silentUntil(office, jan(4, 7))).toBe(jan(4, 9));
    expect(silentUntil(office, jan(1, 20))).toBe(jan(4, 9));
    expect(silentUntil(office, jan(3, 12))).toBe(jan(4, 9));
  });

  it("une plage qui passe minuit appartient au jour où elle commence", () => {
    const night: NotifyHours = { enabled: true, days: [5], from: "22:00", to: "06:00" };
    expect(silentUntil(night, jan(1, 23))).toBeNull();
    expect(silentUntil(night, jan(2, 5, 59))).toBeNull();
    expect(silentUntil(night, jan(2, 6))).toBe(jan(8, 22));
    // Le vendredi au petit matin est la fin du jeudi, qui n'est pas choisi.
    expect(silentUntil(night, jan(1, 3))).toBe(jan(1, 22));
  });

  it("la même heure deux fois : le jour entier", () => {
    const whole: NotifyHours = { enabled: true, days: [1], from: "00:00", to: "00:00" };
    expect(silentUntil(whole, jan(4, 23, 59))).toBeNull();
    expect(silentUntil(whole, jan(5, 0))).toBe(jan(11, 0));
  });

  it("éteint, absent ou sans jour : jamais de silence", () => {
    for (const hours of [null, undefined, { ...office, enabled: false }, { ...office, days: [] }])
      expect(silentUntil(hours, jan(3, 12))).toBeNull();
  });

  it("reprend à l'heure dite après un changement d'heure", () => {
    // Le dernier dimanche de mars et d'octobre : là où l'heure change, la nuit a 23 ou 25 heures.
    for (const [month, sunday] of [[2, 28], [9, 31]]) {
      const saturday = new Date(2027, month, sunday - 1, 20).getTime();
      const resumed = new Date(silentUntil({ ...office, days: [7] }, saturday) ?? 0);
      expect([resumed.getDate(), resumed.getHours(), resumed.getMinutes()]).toEqual([sunday, 9, 0]);
    }
  });
});

describe("quietAt", () => {
  it("hors des heures : rien à arrêter", () => {
    expect(quietAt(null, office, jan(4, 20))).toEqual({ until: jan(5, 9), scheduled: true });
    expect(quietAt(null, office, jan(4, 12))).toBeNull();
  });

  it("« Ne pas déranger » en plus : la fin est celle des deux ensemble", () => {
    expect(quietAt({ until: jan(4, 13) }, office, jan(4, 12))).toEqual({ until: jan(4, 13), scheduled: false });
    expect(quietAt({ until: jan(4, 18, 30) }, office, jan(4, 17, 30))).toEqual({ until: jan(5, 9), scheduled: false });
    expect(quietAt({ until: null }, office, jan(4, 20))).toEqual({ until: null, scheduled: false });
    // Fini : il ne reste que les heures.
    expect(quietAt({ until: jan(4, 19) }, office, jan(4, 20))).toEqual({ until: jan(5, 9), scheduled: true });
  });
});
