// Parcours d'essai (branche jetable), Mac : compile et lance `micro-webkit.swift`. Seulement sur une
// machine jetable : si WebKit ignorait son micro inventé, il demanderait le vrai.
//
//   node outils/essai-source/micro-webkit.mjs

import { spawnSync } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

import { seulementSurGitHub } from "./commun.mjs";

seulementSurGitHub();
const travail = mkdtempSync(join(tmpdir(), "micro-webkit-"));
try {
  const outil = join(travail, "micro-webkit");
  const lancer = (commande, ...args) => spawnSync(commande, args, { stdio: "inherit", timeout: 420_000 }).status ?? 1;
  process.exitCode = lancer("swiftc", "-O", "-o", outil, join(import.meta.dirname, "micro-webkit.swift")) || lancer(outil);
} finally {
  rmSync(travail, { recursive: true, force: true });
}
