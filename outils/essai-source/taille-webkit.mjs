// Parcours d'essai (branche jetable), Mac : compile et lance `taille-webkit.swift`, avec la page et le
// script de cette branche. Rien ne s'affiche, l'app n'est pas lancée.
//
//   node outils/essai-source/taille-webkit.mjs [dossier de la page]

import { spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const RACINE = join(import.meta.dirname, "../..");

/** Le script que la coque envoie (`once_loaded`, coque.rs), avec SCRIPT à la place de ce qu'elle dit. */
function scriptDeLaCoque() {
  const code = readFileSync(join(RACINE, "src-tauri/src/coque.rs"), "utf8");
  const ecrit = /fn once_loaded\([^]*?format!\(\s*"([^]*?)"\s*\)\n\}/.exec(code)?.[1];
  if (!ecrit) throw new Error("coque.rs n'a plus de `once_loaded` lisible");
  const script = ecrit.replace(/\\\n\s*/g, "").replace("{script}", "SCRIPT").replaceAll("{{", "{").replaceAll("}}", "}");
  if (script.split("SCRIPT").length !== 2) throw new Error("`once_loaded` ne joue pas son script une seule fois");
  return script;
}

const travail = mkdtempSync(join(tmpdir(), "taille-webkit-"));
try {
  const outil = join(travail, "taille-webkit");
  const lancer = (commande, ...args) => spawnSync(commande, args, { stdio: "inherit", timeout: 240_000 }).status ?? 1;
  const compile = lancer("swiftc", "-O", "-o", outil, join(import.meta.dirname, "taille-webkit.swift"));
  process.exitCode = compile || lancer(outil, process.argv[2] ?? join(RACINE, "src-tauri/src/parc"), scriptDeLaCoque());
} finally {
  rmSync(travail, { recursive: true, force: true });
}
