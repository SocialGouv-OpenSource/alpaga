// Texte venu des autres au fil de nos phrases (#333) : ce qu'il faut isoler, et ce
// qu'on retire d'une infobulle, qui ne sait pas isoler.

import { describe, expect, it } from "vitest";
import repli from "./citation-de-repli.json";
import communs from "./sans-marques.json";
import {
  clock,
  doNotDisturbEnd,
  formatCoordinates,
  formatUncertainty,
  formatFullDate,
  formatTime,
  hasVisibleText,
  mapLink,
  mondayAtNine,
  needsIsolation,
  quotePreview,
  spokenTime,
  stripBidiControls,
  stripReplyFallback,
  tomorrowAtNine,
} from "./format";

describe("needsIsolation", () => {
  it("laisse tel quel le texte en lettres latines, chiffres et ponctuation compris", () => {
    const latins = ["Karim Benali", "Élodie Fontaine", "#équipe-produit", "Paul Durand (prestataire)", "Salle 4 · 12 €"];
    for (const texte of latins) expect(needsIsolation(texte), texte).toBe(false);
  });

  it("isole les lettres d'une écriture de droite à gauche", () => {
    // Arabe, hébreu, syriaque, un nom latin avec sa forme arabe, une forme de présentation arabe.
    for (const texte of ["سلمى بن علي", "נועה לוי", "ܫܠܡܐ", "Karim (كريم)", "ﻛﺮﻳﻢ"])
      expect(needsIsolation(texte), texte).toBe(true);
  });

  it("isole les caractères de contrôle du sens d'écriture, même seuls", () => {
    for (const code of [0x061c, 0x200e, 0x200f, 0x202a, 0x202b, 0x202c, 0x202d, 0x202e, 0x2066, 0x2067, 0x2068, 0x2069])
      expect(needsIsolation(`abc${String.fromCodePoint(code)}def`), code.toString(16)).toBe(true);
  });
});

describe("stripBidiControls", () => {
  it("retire les caractères de contrôle, garde les lettres", () => {
    expect(stripBidiControls("‮Karim‬ Benali")).toBe("Karim Benali");
    expect(stripBidiControls("⁧سلمى⁩ ‏بن علي")).toBe("سلمى بن علي");
    expect(stripBidiControls("Julie Moreau")).toBe("Julie Moreau");
  });
});

describe("hasVisibleText (#437, règle readable du moteur, #381)", () => {
  it("sans caractère visible, une famille par cas : refusé", () => {
    for (const [famille, nom] of [
      ["espaces", " \u00a0\u2003\u3000\t"],
      ["contrôles du sens d’écriture", "\u202E\u2066\u200F\u061C"],
      ["largeur nulle et joints", "\u200B\u200C\u200D\u2060\uFEFF"],
      ["autres Default_Ignorable", "\u00AD\u034F\u180E\uFE0F"],
      ["blancs dessinés", "\u3164\u115F\u1160\uFFA0\u2800"],
      ["contrôles C0 et C1 (#468)", "\u0001\u001B\u007F\u0090\u009F"],
    ]) {
      expect(hasVisibleText(nom), famille).toBe(false);
      expect(hasVisibleText(`${nom}a${nom}`), famille).toBe(true);
    }
  });

  it("une lettre, un chiffre, un emoji ou une écriture de droite à gauche : accepté", () => {
    expect(hasVisibleText("Projets")).toBe(true);
    expect(hasVisibleText("42")).toBe(true);
    expect(hasVisibleText("❤\uFE0F")).toBe(true);
    expect(hasVisibleText("سلمى")).toBe(true);
    expect(hasVisibleText("")).toBe(false);
  });
});

describe("formatFullDate (#506)", () => {
  // Dates construites à l’heure locale, comme elles s’affichent : l’essai ne dépend pas du fuseau.
  it("donne le jour de la semaine, le jour, le mois, l’année et l’heure", () => {
    expect(formatFullDate(new Date(2026, 11, 18, 14, 32).getTime())).toBe("vendredi 18 décembre 2026 à 14:32");
    expect(formatFullDate(new Date(2027, 0, 1, 9, 5).getTime())).toBe("vendredi 1 janvier 2027 à 09:05");
    expect(formatFullDate(new Date(2024, 1, 29, 0, 0).getTime())).toBe("jeudi 29 février 2024 à 00:00");
  });

  it("finit par l’heure affichée dans le message", () => {
    const ts = new Date(2026, 6, 14, 23, 59).getTime();
    expect(formatFullDate(ts)).toBe(`mardi 14 juillet 2026 à ${formatTime(ts)}`);
  });
});

describe("ne pas déranger (#645)", () => {
  // Heures locales de l’appareil : l’essai les construit de même, quel que soit le fuseau.
  const at = (day: number, hours: number, minutes = 0) => new Date(2026, 11, day, hours, minutes).getTime();

  it("dit l’heure de fin, le jour même, le lendemain, ou plus tard", () => {
    const now = at(20, 14, 0);
    expect(doNotDisturbEnd(at(20, 15, 30), now)).toBe("jusqu’à 15:30");
    expect(doNotDisturbEnd(at(21, 9), now)).toBe("jusqu’à demain 09:00");
    expect(doNotDisturbEnd(at(23, 9), now)).toBe("jusqu’au 23 décembre à 09:00");
    expect(doNotDisturbEnd(null, now)).toBe("jusqu’à ce que vous l’arrêtiez");
  });

  it("« jusqu’à demain 9 h » : le lendemain à 9 h, même tard le soir ou au changement de mois", () => {
    expect(tomorrowAtNine(at(20, 23, 50))).toBe(at(21, 9));
    expect(tomorrowAtNine(new Date(2026, 11, 31, 8, 0).getTime())).toBe(new Date(2027, 0, 1, 9, 0).getTime());
  });

  it("« lundi à 9 h » (#1776) : le prochain, jamais aujourd’hui", () => {
    const lundi = (d: number) => new Date(2027, 0, d, 9, 0).getTime();
    // Vendredi 1er, dimanche 3 et lundi 4 janvier 2027.
    expect(mondayAtNine(new Date(2027, 0, 1, 15, 0).getTime())).toBe(lundi(4));
    expect(mondayAtNine(new Date(2027, 0, 3, 23, 0).getTime())).toBe(lundi(4));
    expect(mondayAtNine(new Date(2027, 0, 4, 8, 0).getTime())).toBe(lundi(11));
  });
});

describe("position partagée (#782)", () => {
  it("coordonnées à la française, hémisphères compris", () => {
    expect(formatCoordinates(48.8584, 2.2945)).toBe("48,8584° N, 2,2945° E");
    expect(formatCoordinates(-33.856812345, -70.5)).toBe("33,85681° S, 70,5° O");
  });

  it("précision en mètres, avec une espace insécable avant l'unité (#881)", () => {
    expect(formatUncertainty(30)).toBe("à 30\u00a0m près");
    expect(formatUncertainty(29.6)).toBe("à 30\u00a0m près");
    // Le séparateur des milliers du français : une espace fine insécable.
    expect(formatUncertainty(1500)).toBe("à 1\u202f500\u00a0m près");
    expect(formatUncertainty(0.2)).toBe("à 1\u00a0m près");
    // Ni accolade ni lettre en trop, comme le « {N} » d'avant.
    expect(formatUncertainty(30)).not.toMatch(/[{}N]/);
  });

  it("pas de précision quand l'envoyeur n'en donne pas", () => {
    expect(formatUncertainty(null)).toBeNull();
    expect(formatUncertainty(0)).toBeNull();
  });

  it("un lien vers OpenStreetMap, sur le point partagé", () => {
    expect(mapLink(48.8584, 2.2945)).toBe("https://www.openstreetmap.org/?mlat=48.8584&mlon=2.2945#map=16/48.8584/2.2945");
  });
});

describe("quotePreview", () => {
  it("rend les mêmes textes que le moteur (#1145)", () => {
    for (const [body, expected] of communs.exemples) {
      expect(quotePreview(body).replace(/\s+/g, " ").trim(), body).toBe(expected);
    }
  });

  it("retire les marques de mise en forme (#1130)", () => {
    expect(quotePreview("**Réunion** à _10 h_, *salle* `b_2`, ~~annulée~~")).toBe("Réunion à 10 h, salle b_2, annulée");
    expect(quotePreview("# Ordre du jour\n> rappel\n- voir [le plan](https://example.org/plan)")).toBe(
      "Ordre du jour\nrappel\n• voir le plan",
    );
  });

  it("garde ce qui n’est pas une marque", () => {
    for (const text of ["2 * 3 * 4", "mon_nom_de_fichier.txt", "#équipe-produit", "5 > 3", "a*b*c", "https://example.org/_a_b"]) {
      expect(quotePreview(text)).toBe(text);
    }
  });
});

describe("stripReplyFallback", () => {
  it("ôte la citation de repli comme le moteur, à sa forme et quelle que soit la relation (#1021)", () => {
    expect(repli.exemples.length).toBeGreaterThanOrEqual(10);
    for (const [body, kept] of repli.exemples) expect(stripReplyFallback(body), JSON.stringify(body)).toBe(kept);
  });

  it("garde dans l’aperçu les lignes citées tapées (#1021)", () => {
    expect(quotePreview("> <3 merci\n\nÀ tous")).toBe("<3 merci\nÀ tous");
    expect(quotePreview("> * <https://exemple.gouv.fr/demarche> : la procédure\n\nDès lundi")).toBe(
      "• <https://exemple.gouv.fr/demarche> : la procédure\nDès lundi",
    );
    expect(quotePreview("> * <@a:exemple.fr> applaudit\n\nRéponse")).toBe("Réponse");
  });
});

describe("durée d’un son (#964, #1484)", () => {
  it("s’affiche en minutes et secondes", () => {
    expect([0, 7.9, 135].map(clock)).toEqual(["0:00", "0:07", "2:15"]);
  });

  it("se dit en toutes lettres, sans zéro inutile", () => {
    expect([0, 1.4, 60, 135].map(spokenTime)).toEqual(["0 seconde", "1 seconde", "1 minute", "2 minutes 15 secondes"]);
  });
});
