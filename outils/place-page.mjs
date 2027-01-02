// Dit d'où vient une erreur de la page, à partir d'un rapport (#1698, docs/sentry.md).
//
// Usage : node outils/place-page.mjs v0.4.33 main-Dk3fA1b2.js 12 3456
//
// Un rapport porte un fichier de la page livrée, une ligne et une colonne : du code réduit, donc
// illisible. Une construction est reproductible : celle du même tag, refaite ici avec ses cartes,
// donne les mêmes fichiers, et la carte ramène à notre code. Rien n'est donc gardé ni publié à
// chaque version. Une erreur du moteur n'en a pas besoin : son rapport nomme le fichier Rust.
//
// Le tag est copié dans un dossier jetable, ses dépendances installées par « npm ci ».

import { execFileSync } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { createRequire, SourceMap } from "node:module";
import { tmpdir } from "node:os";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

/**
 * La page de l'app, construite en mémoire depuis `root`, avec ses cartes si `maps`. `root` doit être
 * le dossier courant : sinon, d'autres noms de fichiers que ceux de la version (vu sur la 0.4.32).
 */
export async function buildPage(root, maps) {
  const require = createRequire(path.join(root, "package.json"));
  const folder = path.dirname(require.resolve("vite/package.json"));
  const entry = require("vite/package.json").exports["."];
  const { build, loadConfigFromFile } = await import(
    pathToFileURL(path.join(folder, typeof entry === "string" ? entry : (entry.default ?? entry.import))).href
  );
  const file = path.join(root, "vite.config.ts");
  const { config } = await loadConfigFromFile({ command: "build", mode: "production" }, file, root, "silent");
  const result = await build({
    ...config,
    root,
    configFile: false,
    logLevel: "silent",
    // Ce contrôle lirait aussi les cartes, qui portent le code d'avant la traduction. Il ne change
    // rien à ce qui est construit.
    plugins: config.plugins.flat(Infinity).filter((plugin) => plugin && plugin.name !== "alpaga-moteurs-anciens"),
    build: { ...config.build, write: false, sourcemap: maps ? "hidden" : false },
  });
  return new Map([result].flat().flatMap(({ output }) => output).map((one) => [one.fileName, one.code ?? one.source]));
}

/** « src/components/Composer.tsx:12:3 », ou rien si la place n'est pas dans la page. */
export function origin(files, name, line, column) {
  const map = files.get(`assets/${path.basename(name)}.map`);
  if (!map) return undefined;
  const found = new SourceMap(JSON.parse(map.toString())).findOrigin(line, column);
  if (!found.fileName) return undefined;
  return `${path.posix.normalize(path.posix.join("assets", found.fileName)).replace(/^(\.\.\/)+/, "")}:${found.lineNumber}:${found.columnNumber}`;
}

async function main([tag, name, ...place]) {
  const [line, column] = place.map(Number);
  if (!/^v\d+\.\d+\.\d+(-essai\.\d+)?$/.test(tag ?? "") || !name || !(line > 0) || !(column > 0)) {
    console.error("usage : node outils/place-page.mjs <vX.Y.Z> <fichier.js> <ligne> <colonne>");
    return 2;
  }
  const depot = path.join(path.dirname(fileURLToPath(import.meta.url)), "..");
  const copie = mkdtempSync(path.join(tmpdir(), "alpaga-page-"));
  try {
    const archive = execFileSync("git", ["archive", `refs/tags/${tag}`], { cwd: depot, maxBuffer: 2 ** 30 });
    execFileSync("tar", ["-x", "-C", copie], { input: archive });
    execFileSync("npm", ["ci", "--ignore-scripts", "--no-audit", "--no-fund"], { cwd: copie, stdio: ["ignore", "ignore", "inherit"] });
    // Le nom réel du dossier : sur Mac, le dossier temporaire est un lien.
    process.chdir(copie);
    const files = await buildPage(process.cwd(), true);
    const found = origin(files, name, line, column);
    if (!found) {
      console.error(`${name}, ligne ${line}, colonne ${column} : pas dans la page de ${tag}. Le rapport vient-il de cette version ?`);
      return 1;
    }
    console.log(found);
    return 0;
  } finally {
    process.chdir(depot);
    rmSync(copie, { recursive: true, force: true });
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) process.exitCode = await main(process.argv.slice(2));
