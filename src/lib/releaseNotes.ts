// Les notes de la mise à jour proposée (#1340) : le champ `notes` de `latest.json`, que
// `outils/assembler-latest-json.sh` tire de CHANGELOG.md, découpé par version.
//
// `latest.json` n'est pas signé (`updates.rs`) : ce texte est un contenu reçu. Sa taille est
// bornée ici, et il s'affiche comme un message, sans HTML ni image (`markdown.tsx`).

import { version as installed } from "../../package.json";
import type { UpdateStatus } from "./store";

export interface ReleaseNote {
  version: string;
  /** Telle que le journal l'écrit : « 23 décembre 2026 ». */
  date: string;
  /** Markdown. */
  body: string;
}

/** Le script en écrit la moitié au plus : au-delà, ce ne sont pas ses notes. */
const LONGEST = 60_000;

/** « ## 0.4.26 — 23 décembre 2026 ». Une version « (non publiée) » n'a pas cette forme. */
const HEADING = /^## (\d{1,6}\.\d{1,6}\.\d{1,6}) — ([^()]{1,40})$/;

const numbers = (version: string) => version.split(/[-+]/)[0].split(".").map(Number);

/** Positif si `a` est plus récente que `b`. */
function compare(a: string, b: string): number {
  const [x, y] = [numbers(a), numbers(b)];
  return (x[0] ?? 0) - (y[0] ?? 0) || (x[1] ?? 0) - (y[1] ?? 0) || (x[2] ?? 0) - (y[2] ?? 0);
}

/**
 * Les versions plus récentes que `current`, jusqu'à `offered`, la plus récente en tête. Rien si
 * le texte ne se lit pas, ou s'il ne dit rien de la version proposée : les notes d'avant, seules,
 * passeraient pour les siennes.
 */
export function releaseNotes(notes: string | null, current: string, offered: string): ReleaseNote[] {
  if (!notes || notes.length > LONGEST) return [];
  const sections: { version: string; date: string; lines: string[] }[] = [];
  let open: (typeof sections)[number] | null = null;
  for (const line of notes.split(/\r?\n/)) {
    if (line.startsWith("## ")) {
      const read = HEADING.exec(line.trimEnd());
      open = read ? { version: read[1], date: read[2], lines: [] } : null;
      if (open) sections.push(open);
    } else open?.lines.push(line);
  }
  const found = sections
    .filter((s) => compare(s.version, current) > 0 && compare(s.version, offered) <= 0)
    .map(({ version, date, lines }) => ({ version, date, body: lines.join("\n").trim() }))
    .filter((note, i, all) => note.body && all.findIndex((other) => other.version === note.version) === i)
    .sort((a, b) => compare(b.version, a.version));
  return found.length && compare(found[0].version, offered) === 0 ? found : [];
}

/** Pourquoi cette version ne se propose pas sur ce Mac, et quoi faire (#1431). */
export const blockedLine = ({ version, minimum, system }: Extract<UpdateStatus, { kind: "blocked" }>) =>
  `Alpaga ${version} demande macOS ${minimum} ou plus. Ce Mac est sous macOS ${system}. Mettez macOS à jour pour recevoir cette version.`;

/** Les notes à proposer pour cette mise à jour : aucune tant qu'aucune n'est proposée. */
export function notesOf(update: UpdateStatus): ReleaseNote[] {
  return update.kind === "available" ? releaseNotes(update.notes, installed, update.version) : [];
}
